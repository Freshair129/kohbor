//! Synthetic tests for P-HEALTH (MEASURE-001 to MEASURE-003; TP-20). Evidence class: synthetic only.
//! A pass here is not native or live evidence.

use kohbor_measure::*;
use serde_json::Value;

fn spec() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/data/measure-health-events.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("spec file")).expect("spec json")
}

fn retention() -> Option<RetentionCheck> {
    RetentionCheck::parse(
        r#"{"plan":"free","platform_log_days":1,"checked_on":"2026-12-22","dashboard_inspected":true}"#,
    )
}

fn ids() -> Box<dyn FnMut() -> String + Send> {
    let mut n = 0u32;
    Box::new(move || {
        n += 1;
        format!("{n:032x}")
    })
}

fn measure_with(retention: Option<RetentionCheck>) -> Measure {
    let st = Persisted::load(None, || format!("{:032x}", 0xabcdu32));
    Measure::new(st, Limits::default(), retention, ids())
}

fn ctx() -> Context {
    Context {
        app_version: "0.4.0-alpha.5".into(),
        windows_build: 26300,
        channel: Channel::Alpha,
        gpu_vendor: GpuVendor::Nvidia,
        gpu_tier: GpuTier::Mid,
        ram_bucket: RamBucket::R16To32,
        screen_bucket: ScreenBucket::Fhd,
    }
}

/// The tag only labels the call site; the closed code list has one crash code.
fn crash(_tag: &str) -> HealthEvent {
    HealthEvent {
        context: ctx(),
        data: HealthData::Crash {
            module: CrashModule::Overlay,
            code: CrashCode::Panic3,
        },
    }
}

fn perf() -> HealthEvent {
    let s = |m: f64, p: f64| Stat { median: m, p95: p };
    HealthEvent {
        context: ctx(),
        data: HealthData::PerfSession {
            cpu_pct: s(3.2, 9.0),
            ram_mb: s(410.0, 480.0),
            frame_ms: s(4.0, 9.5),
            detect_ms: s(12.0, 40.0),
        },
    }
}

const T0: u64 = 1_766_374_000; // 2025-12-22, any fixed instant

fn on() -> Measure {
    let mut m = measure_with(retention());
    m.grant(T0).unwrap();
    // let the granted consent reach the server first
    let t = m.next_send(GamePhase::Idle, true, T0).unwrap();
    assert_eq!(t.kind, TicketKind::Control(ControlKind::ConsentGranted));
    assert_eq!(m.finish(&t, Ok(()), T0), FinishOutcome::Sent);
    m
}

// ---- MEASURE-001 -------------------------------------------------------------------------------------------

#[test]
fn fresh_state_is_off_and_sends_nothing() {
    let mut m = measure_with(retention());
    assert!(!m.is_on());
    assert_eq!(
        m.record(&crash("x"), T0),
        RecordOutcome::Dropped(DroppedBecause::NotConsented)
    );
    assert!(m.next_send(GamePhase::Idle, true, T0).is_none());
    assert!(m.sent_log().is_empty());
}

#[test]
fn unrecorded_retention_hides_the_switch_and_blocks_consent() {
    let mut m = measure_with(None);
    assert!(!m.switch_visible());
    assert_eq!(m.grant(T0), Err(GrantError::SwitchHidden));
    assert!(m.next_send(GamePhase::Idle, true, T0).is_none());
    assert!(RetentionCheck::parse("{}").is_none());
    assert!(RetentionCheck::parse(r#"{"plan":"gold","platform_log_days":1,"checked_on":"2026-12-22","dashboard_inspected":true}"#).is_none());
    assert!(RetentionCheck::parse(r#"{"plan":"free","platform_log_days":0,"checked_on":"2026-12-22","dashboard_inspected":true}"#).is_none());
}

#[test]
fn consent_text_names_the_provider_ip_and_the_recorded_days() {
    let c = consent_copy(&retention().unwrap());
    assert!(
        c.provider_ip.contains("Supabase")
            && c.provider_ip.contains("IP")
            && c.provider_ip.contains("1 วัน")
    );
    assert!(!c.never.is_empty() && c.never.contains("ไม่เก็บ IP"));
    let pro = RetentionCheck::parse(r#"{"plan":"pro","platform_log_days":7,"checked_on":"2026-12-22","dashboard_inspected":true}"#).unwrap();
    assert!(consent_copy(&pro).provider_ip.contains("7 วัน"));
}

#[test]
fn raised_consent_version_turns_the_purpose_off_until_asked_again() {
    let mut m = on();
    let mut st: Value = serde_json::from_str(&m.persisted().to_json()).unwrap();
    st["consent_version"] = Value::from(0); // older than the current version
    let older = Persisted::load(Some(&st.to_string()), || "0".repeat(32));
    let mut m2 = Measure::new(older, Limits::default(), retention(), ids());
    assert!(!m2.is_on());
    assert_eq!(
        m2.record(&crash("x"), T0),
        RecordOutcome::Dropped(DroppedBecause::NotConsented)
    );
    m2.grant(T0 + 1).unwrap();
    assert!(m2.is_on());
    let _ = &mut m;
}

#[test]
fn corrupt_or_missing_state_loads_as_off_with_a_new_id() {
    for bad in [None, Some(""), Some("{"), Some(r#"{"schema":1}"#)] {
        let st = Persisted::load(bad, || "f".repeat(32));
        let m = Measure::new(st, Limits::default(), retention(), ids());
        assert!(!m.is_on());
        assert_eq!(m.installation_id(), "f".repeat(32));
    }
}

// ---- MEASURE-002 -------------------------------------------------------------------------------------------

#[test]
fn payload_is_the_closed_list_and_matches_the_spec_file() {
    let body = build_payload(&perf(), "2026-12-22T03:47Z", &"a".repeat(32), 1).unwrap();
    let v: Value = serde_json::from_str(&body).unwrap();
    let spec = spec();
    let envelope: Vec<&str> = spec["payload_shape"]["envelope"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut want = envelope.clone();
    want.sort_unstable();
    assert_eq!(keys, want);
    let ctx_keys: Vec<&str> = spec["context"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut have: Vec<&str> = v["context"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut want_ctx = ctx_keys.clone();
    have.sort_unstable();
    want_ctx.sort_unstable();
    assert_eq!(have, want_ctx);
    for e in spec["events"].as_array().unwrap() {
        let data: Vec<&str> = e["data"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let sample = match e["id"].as_str().unwrap() {
            "crash" => crash("c1"),
            "failure" => HealthEvent {
                context: ctx(),
                data: HealthData::Failure {
                    area: FailureArea::Update,
                    reason: FailureReason::Timeout,
                },
            },
            _ => perf(),
        };
        let b: Value = serde_json::from_str(
            &build_payload(&sample, "2026-12-22T03:47Z", &"a".repeat(32), 1).unwrap(),
        )
        .unwrap();
        assert_eq!(b["event"], e["id"]);
        let mut got: Vec<&str> = b["data"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut want = data.clone();
        got.sort_unstable();
        want.sort_unstable();
        assert_eq!(got, want, "data keys of {}", e["id"]);
    }
    // enum values in the spec file are exactly the code's lists
    let list = |p: &Value| -> Vec<String> {
        p["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_owned())
            .collect()
    };
    let owned = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
    assert_eq!(list(&spec["context"]["channel"]), owned(Channel::ALL));
    assert_eq!(list(&spec["context"]["gpu_vendor"]), owned(GpuVendor::ALL));
    assert_eq!(list(&spec["context"]["gpu_tier"]), owned(GpuTier::ALL));
    assert_eq!(list(&spec["context"]["ram_bucket"]), owned(RamBucket::ALL));
    assert_eq!(
        list(&spec["context"]["screen_bucket"]),
        owned(ScreenBucket::ALL)
    );
    assert_eq!(
        list(&spec["events"][0]["data"]["module"]),
        owned(CrashModule::ALL)
    );
    assert_eq!(
        list(&spec["events"][1]["data"]["area"]),
        owned(FailureArea::ALL)
    );
    assert_eq!(spec["requirements"].as_array().unwrap().len(), 3);
}

#[test]
fn an_unknown_field_drops_the_whole_event() {
    let body = build_payload(&crash("c1"), "2026-12-22T03:47Z", &"a".repeat(32), 1).unwrap();
    let mut v: Value = serde_json::from_str(&body).unwrap();
    v["extra"] = Value::from("x");
    assert!(matches!(
        validate_payload(&v.to_string()),
        Err(DropReason::UnknownField(_))
    ));
    for (path, key) in [("context", "hostname"), ("data", "stack")] {
        let mut v: Value = serde_json::from_str(&body).unwrap();
        v[path][key] = Value::from("C:\\Users\\x");
        assert!(
            matches!(
                validate_payload(&v.to_string()),
                Err(DropReason::UnknownField(_))
            ),
            "{path}.{key}"
        );
    }
    let mut v: Value = serde_json::from_str(&body).unwrap();
    v["data"].as_object_mut().unwrap().remove("code");
    assert!(matches!(
        validate_payload(&v.to_string()),
        Err(DropReason::MissingField("code"))
    ));
}

#[test]
fn only_listed_codes_can_be_sent_and_the_lists_match_the_spec_file() {
    let body = build_payload(&crash("c1"), "2026-12-22T03:47Z", &"a".repeat(32), 1).unwrap();
    for bad in [
        "C:\\Users\\bob\\app.exe",
        "a/b",
        "has space",
        "dota2.exe",
        "UPPER",
        "",
        "c1",
        "panic_4",
        "ไทย",
    ] {
        let mut v: Value = serde_json::from_str(&body).unwrap();
        v["data"]["code"] = Value::from(bad);
        assert_eq!(
            validate_payload(&v.to_string()),
            Err(DropReason::BadValue("code")),
            "{bad:?}"
        );
    }
    let f = HealthEvent {
        context: ctx(),
        data: HealthData::Failure {
            area: FailureArea::Update,
            reason: FailureReason::GsiTimeout3,
        },
    };
    let fb = build_payload(&f, "2026-12-22T03:47Z", &"a".repeat(32), 1).unwrap();
    let mut v: Value = serde_json::from_str(&fb).unwrap();
    v["data"]["reason"] = Value::from("any_other_reason");
    assert_eq!(
        validate_payload(&v.to_string()),
        Err(DropReason::BadValue("reason"))
    );
    let spec = spec();
    let list = |p: &Value| -> Vec<String> {
        p["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_owned())
            .collect()
    };
    let owned = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
    assert_eq!(
        list(&spec["events"][0]["data"]["code"]),
        owned(CrashCode::ALL)
    );
    assert_eq!(
        list(&spec["events"][1]["data"]["reason"]),
        owned(FailureReason::ALL)
    );
}

#[test]
fn perf_values_must_be_sane_and_p95_not_below_median() {
    let bad = |s: Stat| HealthEvent {
        context: ctx(),
        data: HealthData::PerfSession {
            cpu_pct: s,
            ram_mb: s,
            frame_ms: s,
            detect_ms: s,
        },
    };
    for s in [
        Stat {
            median: 5.0,
            p95: 1.0,
        },
        Stat {
            median: -1.0,
            p95: 1.0,
        },
        Stat {
            median: f64::NAN,
            p95: 1.0,
        },
        Stat {
            median: 0.0,
            p95: 1.0e9,
        },
    ] {
        assert!(build_payload(&bad(s), "2026-12-22T03:47Z", &"a".repeat(32), 1).is_err());
    }
}

#[test]
fn utc_minute_formats_known_instants() {
    assert_eq!(utc_minute(0), "1970-01-01T00:00Z");
    assert_eq!(
        utc_minute(951_782_400 + 3600 * 12 + 60 * 7 + 59),
        "2000-02-29T12:07Z"
    );
    assert_eq!(utc_minute(1_798_761_600 - 1), "2026-12-31T23:59Z");
}

#[test]
fn nothing_is_sent_in_draft_pregame_or_live_and_it_goes_after_the_match() {
    let mut m = on();
    assert_eq!(m.record(&crash("a1"), T0), RecordOutcome::Queued);
    for phase in [
        GamePhase::Draft,
        GamePhase::Pregame,
        GamePhase::Live,
        GamePhase::Unknown,
    ] {
        assert!(m.next_send(phase, true, T0 + 5).is_none(), "{phase:?}");
    }
    assert_eq!(m.queued(), 1);
    assert!(
        m.next_send(GamePhase::PostMatch, false, T0 + 5).is_none(),
        "offline"
    );
    let t = m.next_send(GamePhase::PostMatch, true, T0 + 5).unwrap();
    assert_eq!(t.kind, TicketKind::Event);
    assert_eq!(m.finish(&t, Ok(()), T0 + 6), FinishOutcome::Sent);
    assert_eq!(m.queued(), 0);
}

#[test]
fn the_sent_log_equals_the_bytes_sent() {
    let mut m = on();
    m.record(&perf(), T0);
    let t = m.next_send(GamePhase::Idle, true, T0).unwrap();
    let log = m.sent_log();
    assert_eq!(log.last().unwrap().body, t.body);
    assert_eq!(log.last().unwrap().kind, "event");
    assert_eq!(log[0].kind, "consent_granted");
}

#[test]
fn the_queue_is_bounded_by_count_and_age_and_drops_the_oldest() {
    let st = Persisted::load(None, || "a".repeat(32));
    let mut m = Measure::new(
        st,
        Limits {
            max_events: 3,
            max_age_secs: 100,
        },
        retention(),
        ids(),
    );
    m.grant(T0).unwrap();
    // closed code lists leave no room for a distinguishing code, so the events differ by kind
    let failure = HealthEvent {
        context: ctx(),
        data: HealthData::Failure {
            area: FailureArea::Update,
            reason: FailureReason::Timeout,
        },
    };
    let seq = [
        crash("0"),
        failure.clone(),
        perf(),
        crash("3"),
        failure.clone(),
    ];
    for (i, e) in seq.iter().enumerate() {
        m.record(e, T0 + i as u64);
    }
    assert_eq!(m.queued(), 3);
    // the control request goes first, then the oldest surviving event is the third one (the perf event)
    let c = m.next_send(GamePhase::Idle, true, T0 + 5).unwrap();
    m.finish(&c, Ok(()), T0 + 5);
    let t = m.next_send(GamePhase::Idle, true, T0 + 5).unwrap();
    assert!(t.body.contains("perf_session"));
    m.finish(&t, Err(SendError::Network), T0 + 5);
    // everything older than 100 s is dropped, not sent late
    assert!(m.next_send(GamePhase::Idle, true, T0 + 5 + 200).is_none());
    assert_eq!(m.queued(), 0);
}

#[test]
fn a_failure_backs_off_boundedly_and_never_blocks() {
    let mut m = on();
    m.record(&crash("a1"), T0);
    let mut now = T0;
    let mut last_wait = 0;
    for _ in 0..12 {
        let t = m.next_send(GamePhase::Idle, true, now).unwrap();
        let FinishOutcome::Retry { retry_at_secs } = m.finish(&t, Err(SendError::Network), now)
        else {
            panic!()
        };
        assert!(m.next_send(GamePhase::Idle, true, now).is_none());
        last_wait = retry_at_secs - now;
        assert!(last_wait <= BACKOFF_CAP_SECS);
        now = retry_at_secs;
    }
    assert_eq!(last_wait, BACKOFF_CAP_SECS);
    assert_eq!(m.queued(), 1, "the event is kept, not lost");
    // a server refusal drops the event instead of retrying forever
    let t = m.next_send(GamePhase::Idle, true, now).unwrap();
    assert_eq!(
        m.finish(&t, Err(SendError::Rejected), now),
        FinishOutcome::EventDropped
    );
    assert_eq!(m.queued(), 0);
}

#[test]
fn event_kinds_are_limited_to_the_closed_list() {
    let spec = spec();
    let ids: Vec<&str> = spec["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["crash", "failure", "perf_session"]);
}

// ---- MEASURE-003 -------------------------------------------------------------------------------------------

#[test]
fn revoke_stops_sending_and_late_responses_change_nothing() {
    let mut m = on();
    m.record(&crash("a1"), T0);
    m.record(&crash("a2"), T0);
    let in_flight = m.next_send(GamePhase::Idle, true, T0).unwrap();
    m.revoke(false, T0 + 1);
    assert_eq!(m.queued(), 0, "queued sends are cancelled");
    assert_eq!(
        m.record(&crash("a3"), T0 + 1),
        RecordOutcome::Dropped(DroppedBecause::NotConsented)
    );
    assert_eq!(m.finish(&in_flight, Ok(()), T0 + 2), FinishOutcome::Ignored);
    // only the revoke notice may still go out, then nothing
    let t = m.next_send(GamePhase::Idle, true, T0 + 2).unwrap();
    assert_eq!(t.kind, TicketKind::Control(ControlKind::ConsentRevoked));
    assert!(t.body.contains("\"revoked\""));
    assert_eq!(m.finish(&t, Ok(()), T0 + 2), FinishOutcome::Sent);
    assert!(m.next_send(GamePhase::Idle, true, T0 + 3).is_none());
    assert!(!m.delete_pending());
}

#[test]
fn revoke_notice_also_waits_for_a_safe_game_phase() {
    let mut m = on();
    m.revoke(false, T0);
    assert!(m.next_send(GamePhase::Live, true, T0).is_none());
    assert!(m.next_send(GamePhase::Idle, true, T0).is_some());
}

#[test]
fn delete_revoke_rotates_the_id_only_after_the_server_answers() {
    let mut m = on();
    let old = m.installation_id().to_owned();
    m.revoke(true, T0 + 1);
    assert!(m.delete_pending());
    assert_eq!(
        m.grant(T0 + 2),
        Err(GrantError::DeletePending),
        "no consent on the old id while a delete is open"
    );
    // a failing delete is reported, the id is not rotated, nothing else is sent
    let t = m.next_send(GamePhase::Idle, true, T0 + 2).unwrap();
    assert_eq!(t.kind, TicketKind::Control(ControlKind::Delete));
    assert!(t.body.contains(&old) && t.body.contains("\"delete\""));
    let FinishOutcome::DeleteFailed { retry_at_secs } =
        m.finish(&t, Err(SendError::Network), T0 + 2)
    else {
        panic!()
    };
    assert_eq!(m.installation_id(), old);
    assert!(m.next_send(GamePhase::Idle, true, T0 + 2).is_none());
    let t2 = m.next_send(GamePhase::Idle, true, retry_at_secs).unwrap();
    assert_eq!(
        m.finish(&t2, Ok(()), retry_at_secs),
        FinishOutcome::DeleteDone
    );
    assert_ne!(m.installation_id(), old);
    assert!(!m.delete_pending());
    assert!(m
        .next_send(GamePhase::Idle, true, retry_at_secs + 1)
        .is_none());
    // consent can be given again, on the new id
    m.grant(retry_at_secs + 2).unwrap();
}

#[test]
fn keep_revoke_keeps_the_id_and_a_pending_delete_is_not_downgraded() {
    let mut m = on();
    let old = m.installation_id().to_owned();
    m.revoke(false, T0);
    let t = m.next_send(GamePhase::Idle, true, T0).unwrap();
    m.finish(&t, Ok(()), T0);
    assert_eq!(m.installation_id(), old);
    m.revoke(true, T0 + 5);
    m.revoke(false, T0 + 6);
    assert!(m.delete_pending());
}

#[test]
fn revoking_a_never_granted_switch_sends_nothing() {
    let mut m = measure_with(retention());
    m.revoke(false, T0);
    assert!(m.next_send(GamePhase::Idle, true, T0).is_none());
}

#[test]
fn state_round_trips_and_a_tampered_queue_entry_is_dropped_on_load() {
    let mut m = on();
    m.record(&crash("a1"), T0);
    let json = m.persisted().to_json();
    let back = Persisted::load(Some(&json), || "9".repeat(32));
    let m2 = Measure::new(back, Limits::default(), retention(), ids());
    assert!(m2.is_on());
    assert_eq!(m2.queued(), 1);
    assert_eq!(m2.installation_id(), m.installation_id());
    let mut v: Value = serde_json::from_str(&json).unwrap();
    v["queue"][0]["body"] = Value::from("{\"event\":\"crash\",\"stack\":\"C:\\\\x\"}");
    let back = Persisted::load(Some(&v.to_string()), || "9".repeat(32));
    assert_eq!(
        Measure::new(back, Limits::default(), retention(), ids()).queued(),
        0
    );
}

#[test]
fn random_ids_are_32_hex_and_differ() {
    let (a, b) = (random_installation_id(), random_installation_id());
    assert_eq!(a.len(), 32);
    assert!(a
        .bytes()
        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
    assert_ne!(a, b);
}

#[test]
fn control_bodies_validate_against_the_closed_list() {
    let id = "a".repeat(32);
    let ok = format!(
        r#"{{"kind":"consent","installation_id":"{id}","purpose":"P-HEALTH","state":"granted","consent_version":1,"time":"2026-12-22T03:47Z"}}"#
    );
    assert!(validate_control_body(&ok).is_ok());
    assert!(
        validate_control_body(&ok.replace("P-HEALTH", "P-USAGE")).is_err(),
        "other purposes are not accepted"
    );
    assert!(validate_control_body(&ok.replace("}", ",\"email\":\"x\"}")).is_err());
    let del = format!(r#"{{"kind":"delete","installation_id":"{id}","purpose":"P-HEALTH"}}"#);
    assert!(validate_control_body(&del).is_ok());
}

// ---- F2: a stale granted notice is never sent under a newer consent_version -----------------------------

#[test]
fn granted_notice_carries_the_accepted_version() {
    let mut m = measure_with(retention());
    m.grant(T0).unwrap();
    let t = m.next_send(GamePhase::Idle, true, T0).unwrap();
    let v: Value = serde_json::from_str(&t.body).unwrap();
    assert_eq!(v["consent_version"], CONSENT_VERSION);
    assert_eq!(v["state"], "granted");
}

#[test]
fn a_pending_granted_notice_from_an_older_version_is_dropped_not_resent_as_current() {
    let mut m = measure_with(retention());
    m.grant(T0).unwrap(); // notice pending, never sent
    let mut st: Value = serde_json::from_str(&m.persisted().to_json()).unwrap();
    // as if the player accepted an older version, then the app was updated to a newer one
    st["consent_version"] = Value::from(0);
    st["control"]["version"] = Value::from(0);
    let older = Persisted::load(Some(&st.to_string()), || "0".repeat(32));
    let mut m2 = Measure::new(older, Limits::default(), retention(), ids());
    assert!(!m2.is_on());
    assert!(
        m2.next_send(GamePhase::Idle, true, T0 + 1).is_none(),
        "nothing may be sent for the stale grant"
    );
    assert!(m2.sent_log().is_empty());
    // a notice made by a fresh grant carries the current version again
    m2.grant(T0 + 2).unwrap();
    let t = m2.next_send(GamePhase::Idle, true, T0 + 2).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&t.body).unwrap()["consent_version"],
        CONSENT_VERSION
    );
}

#[test]
fn stored_state_without_a_notice_version_is_treated_as_stale() {
    let mut m = measure_with(retention());
    m.grant(T0).unwrap();
    assert_eq!(m.record(&crash("a1"), T0), RecordOutcome::Queued);
    let mut st: Value = serde_json::from_str(&m.persisted().to_json()).unwrap();
    st["control"].as_object_mut().unwrap().remove("version");
    let loaded = Persisted::load(Some(&st.to_string()), || "0".repeat(32));
    let mut m2 = Measure::new(loaded, Limits::default(), retention(), ids());
    assert!(m2.next_send(GamePhase::Idle, true, T0).is_none());
}

#[test]
fn revoke_replaces_a_pending_granted_notice_and_keeps_the_accepted_version() {
    let mut m = measure_with(retention());
    m.grant(T0).unwrap();
    m.revoke(false, T0 + 1);
    let t = m.next_send(GamePhase::Idle, true, T0 + 1).unwrap();
    assert_eq!(t.kind, TicketKind::Control(ControlKind::ConsentRevoked));
    let v: Value = serde_json::from_str(&t.body).unwrap();
    assert_eq!(v["state"], "revoked");
    assert_eq!(v["consent_version"], CONSENT_VERSION);
    assert!(validate_control_body(&t.body).is_ok());
}

// ---- N1, N2, F8, F4, F6 --------------------------------------------------------------------------------

fn generation(m: &Measure) -> u64 {
    serde_json::from_str::<Value>(&m.persisted().to_json()).unwrap()["generation"]
        .as_u64()
        .unwrap()
}

#[test]
fn n1_state_saved_without_a_consent_version_switches_consent_off() {
    let mut m = on();
    m.record(&crash("a1"), T0);
    assert_eq!(m.queued(), 1);
    let gen_before = generation(&m);
    let mut st: Value = serde_json::from_str(&m.persisted().to_json()).unwrap();
    st.as_object_mut().unwrap().remove("consent_version");
    let loaded = Persisted::load(Some(&st.to_string()), || "0".repeat(32));
    let mut m2 = Measure::new(loaded, Limits::default(), retention(), ids());
    assert!(!m2.is_on());
    assert_eq!(m2.queued(), 0, "the queue is cleared");
    assert_eq!(generation(&m2), gen_before + 1, "the generation moves");
    assert_eq!(m2.installation_id(), m.installation_id(), "the id is kept");
    assert_eq!(
        m2.record(&crash("a2"), T0 + 1),
        RecordOutcome::Dropped(DroppedBecause::NotConsented)
    );
    assert!(m2.next_send(GamePhase::Idle, true, T0 + 1).is_none());
}

#[test]
fn n2_a_saved_revoke_never_carries_version_zero() {
    let mut m = on();
    m.revoke(false, T0 + 1);
    let mut st: Value = serde_json::from_str(&m.persisted().to_json()).unwrap();
    st["control"]["version"] = Value::from(0);
    let loaded = Persisted::load(Some(&st.to_string()), || "0".repeat(32));
    let mut m2 = Measure::new(loaded, Limits::default(), retention(), ids());
    let t = m2.next_send(GamePhase::Idle, true, T0 + 2).unwrap();
    assert_eq!(t.kind, TicketKind::Control(ControlKind::ConsentRevoked));
    let v: Value = serde_json::from_str(&t.body).unwrap();
    assert_eq!(v["consent_version"], 1);
    assert!(validate_control_body(&t.body).is_ok());
    // and an old save with no version field at all behaves the same
    st["control"].as_object_mut().unwrap().remove("version");
    let loaded = Persisted::load(Some(&st.to_string()), || "0".repeat(32));
    let mut m3 = Measure::new(loaded, Limits::default(), retention(), ids());
    let t = m3.next_send(GamePhase::Idle, true, T0 + 2).unwrap();
    assert!(validate_control_body(&t.body).is_ok());
}

fn pro() -> Option<RetentionCheck> {
    RetentionCheck::parse(
        r#"{"plan":"pro","platform_log_days":7,"checked_on":"2026-12-22","dashboard_inspected":true}"#,
    )
}

#[test]
fn f8_consent_is_tied_to_the_retention_record_it_was_given_under() {
    let mut m = on();
    m.record(&crash("a1"), T0);
    let json = m.persisted().to_json();
    // same record: still on
    let same = Measure::new(
        Persisted::load(Some(&json), || "0".repeat(32)),
        Limits::default(),
        retention(),
        ids(),
    );
    assert!(same.is_on());
    assert_eq!(same.queued(), 1);
    // a changed plan or number of days: off, queue cleared, until asked again
    let mut changed = Measure::new(
        Persisted::load(Some(&json), || "0".repeat(32)),
        Limits::default(),
        pro(),
        ids(),
    );
    assert!(!changed.is_on());
    assert_eq!(changed.queued(), 0);
    assert_eq!(
        changed.record(&crash("a2"), T0 + 1),
        RecordOutcome::Dropped(DroppedBecause::NotConsented)
    );
    changed.grant(T0 + 2).unwrap();
    assert!(changed.is_on());
    // the new consent is bound to the new record
    let again = Measure::new(
        Persisted::load(Some(&changed.persisted().to_json()), || "0".repeat(32)),
        Limits::default(),
        pro(),
        ids(),
    );
    assert!(again.is_on());
    // stored state from before the field existed counts as different
    let mut old: Value = serde_json::from_str(&json).unwrap();
    old.as_object_mut().unwrap().remove("consent_retention");
    let legacy = Measure::new(
        Persisted::load(Some(&old.to_string()), || "0".repeat(32)),
        Limits::default(),
        retention(),
        ids(),
    );
    assert!(!legacy.is_on());
}

#[test]
fn f8_a_stale_granted_notice_is_dropped_when_the_retention_record_changed() {
    let mut m = measure_with(retention());
    m.grant(T0).unwrap(); // notice pending
    let json = m.persisted().to_json();
    let mut m2 = Measure::new(
        Persisted::load(Some(&json), || "0".repeat(32)),
        Limits::default(),
        pro(),
        ids(),
    );
    assert!(m2.next_send(GamePhase::Idle, true, T0 + 1).is_none());
}

#[test]
fn consent_text_names_coarse_location_and_tls_fingerprint_and_is_marked_as_a_draft() {
    let c = consent_copy(&retention().unwrap());
    assert!(c.provider_ip.contains("IP"));
    assert!(c.provider_ip.contains("ตำแหน่งโดยประมาณ"));
    assert!(c.provider_ip.contains("TLS"));
    assert!(c.draft_notice.contains("ยังไม่ผ่านผู้ตรวจภาษาไทย"));
}

#[test]
fn consent_text_promises_only_what_exists() {
    let c = consent_copy(&retention().unwrap());
    assert!(!c.retention.contains("แล้วเหลือเฉพาะค่ารวม"));
    assert!(c.retention.contains("12 เดือน") && c.retention.contains("ลบโดยงานอัตโนมัติ"));
    // Rows carry no name or email, so the text must not promise deletion on request by email.
    assert!(c.revoke.contains("การลบทำจากในแอป") && c.revoke.contains("อีเมลคำเชิญ"));
    assert!(!c.stored.contains("มีเฉพาะเจ้าของ"));
    assert!(c.stored.contains("ยังไม่ถูกบันทึก"));
}

// ---- B3: a pending granted notice is never sent unless the purpose is on --------------------------------

#[test]
fn b3_pending_grant_without_a_retention_record_is_not_sent() {
    let mut m = measure_with(retention());
    m.grant(T0).unwrap(); // notice pending, never sent
    let json = m.persisted().to_json();
    // the retention record is missing or unparsable at the next start
    let mut m2 = Measure::new(
        Persisted::load(Some(&json), || "0".repeat(32)),
        Limits::default(),
        RetentionCheck::parse("not json"),
        ids(),
    );
    assert!(!m2.is_on());
    assert!(m2.next_send(GamePhase::Idle, true, T0 + 1).is_none());
    assert!(m2.sent_log().is_empty());
}

#[test]
fn b3_pending_grant_in_state_without_a_consent_version_is_not_sent() {
    let mut m = measure_with(retention());
    m.grant(T0).unwrap(); // notice pending (version 1), never sent
    let mut st: Value = serde_json::from_str(&m.persisted().to_json()).unwrap();
    st.as_object_mut().unwrap().remove("consent_version");
    let mut m2 = Measure::new(
        Persisted::load(Some(&st.to_string()), || "0".repeat(32)),
        Limits::default(),
        retention(),
        ids(),
    );
    assert!(!m2.is_on());
    assert!(m2.next_send(GamePhase::Idle, true, T0 + 1).is_none());
    assert!(m2.sent_log().is_empty());
}

#[test]
fn b3_revoke_and_delete_notices_stay_sendable_without_a_retention_record() {
    let mut m = on();
    m.revoke(false, T0 + 1);
    let json = m.persisted().to_json();
    let mut m2 = Measure::new(
        Persisted::load(Some(&json), || "0".repeat(32)),
        Limits::default(),
        None,
        ids(),
    );
    let t = m2.next_send(GamePhase::Idle, true, T0 + 2).unwrap();
    assert_eq!(t.kind, TicketKind::Control(ControlKind::ConsentRevoked));
    let mut d = on();
    d.revoke(true, T0 + 1);
    let mut d2 = Measure::new(
        Persisted::load(Some(&d.persisted().to_json()), || "0".repeat(32)),
        Limits::default(),
        None,
        ids(),
    );
    let t = d2.next_send(GamePhase::Idle, true, T0 + 2).unwrap();
    assert_eq!(t.kind, TicketKind::Control(ControlKind::Delete));
}

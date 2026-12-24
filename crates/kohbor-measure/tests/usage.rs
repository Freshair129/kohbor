//! Synthetic tests for the P-USAGE core. Evidence class: synthetic only.

use std::collections::BTreeMap;

use kohbor_measure::*;
use serde_json::Value;

fn spec() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/data/measure-usage-events.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("spec file")).expect("spec json")
}

fn retention() -> Option<RetentionCheck> {
    RetentionCheck::parse(
        r#"{"plan":"free","platform_log_days":1,"checked_on":"2026-12-22","dashboard_inspected":true}"#,
    )
}

fn context() -> UsageContext {
    UsageContext {
        app_version: "0.4.0-alpha.5".into(),
        channel: Channel::Alpha,
    }
}

const DAY: u64 = 86_400;
const T0: u64 = 20_000 * DAY + 3600;

fn off() -> UsageCollector {
    UsageCollector::open(None, None, context(), retention())
}

fn on() -> UsageCollector {
    let mut c = off();
    c.engine().grant(T0).unwrap();
    c
}

/// Sends everything that is queued and returns the bodies.
fn drain(c: &mut UsageCollector, now: u64) -> Vec<String> {
    let mut bodies = Vec::new();
    while let Some(t) = c.engine().next_send(GamePhase::Idle, true, now) {
        bodies.push(t.body.clone());
        c.engine().finish(&t, Ok(()), now);
    }
    bodies
}

fn events(bodies: &[String]) -> Vec<String> {
    bodies
        .iter()
        .filter_map(|b| {
            let v: Value = serde_json::from_str(b).unwrap();
            v["event"].as_str().map(str::to_owned)
        })
        .collect()
}

fn ai(day: &str) -> AiUsageDay {
    AiUsageDay {
        day: day.into(),
        route: AiRoute::ByokCloud,
        provider: AiProvider::Anthropic,
        actions: 2,
        calls: 6,
        calls_failed: 1,
        calls_cancelled: 0,
        input_tokens: Some(1200),
        output_tokens: Some(300),
        cache_read_tokens: None,
        cache_write_tokens: None,
        reasoning_tokens: None,
        cost_nano_usd: Some(4_000_000),
        cost_complete: false,
        digest_tokens_est: Some(900),
        history_tokens_est: None,
        tool_calls: BTreeMap::from([(AiTool::GetItems, 2)]),
        duration_ms: Some((900, 2400)),
        first_byte_ms_median: Some(350),
        prompt_version: "v1".into(),
    }
}

#[test]
fn lists_match_the_spec_file() {
    let spec = spec();
    let list = |v: &Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(spec["purpose"], USAGE_PURPOSE);
    assert_eq!(list(&spec["enums"]["page"]), Page::ALL);
    assert_eq!(list(&spec["enums"]["module"]), Module::ALL);
    assert_eq!(list(&spec["enums"]["route"]), AiRoute::ALL);
    assert_eq!(list(&spec["enums"]["provider"]), AiProvider::ALL);
    assert_eq!(list(&spec["enums"]["tool"]), AiTool::ALL);
    assert!(list(&spec["controls"]).is_empty() && list(&spec["models"]).is_empty());
}

#[test]
fn off_counts_and_sends_nothing() {
    let mut c = off();
    c.start_run(T0, true);
    c.add_run_seconds(600, T0);
    c.add_page_seconds(Page::Live, 60, T0);
    c.set_module(Module::Voice, true, T0);
    c.roll(T0 + DAY);
    assert_eq!(c.tally(), &UsageTally::default());
    assert!(drain(&mut c, T0 + DAY).is_empty());
}

#[test]
fn a_day_of_use_becomes_the_listed_events() {
    let mut c = on();
    c.start_run(T0, true);
    c.add_run_seconds(600, T0);
    c.add_page_seconds(Page::Live, 60, T0);
    c.add_page_seconds(Page::Live, 30, T0 + 100);
    c.set_module(Module::Voice, false, T0);
    let day1 = drain(&mut c, T0 + 200);
    assert_eq!(events(&day1), ["active_day", "first_run"]);
    let tally = c.tally().to_json();
    let mut bodies = day1;
    c.start_run(T0 + DAY, false);
    let day2 = drain(&mut c, T0 + DAY);
    assert_eq!(
        events(&day2),
        ["app_run", "page_day", "module_day", "active_day"]
    );
    bodies.extend(day2);
    let page: Value = serde_json::from_str(&bodies[bodies.len() - 3]).unwrap();
    assert_eq!(page["data"]["seconds"], 90);
    assert_eq!(page["data"]["day"], utc_day(T0));
    assert_eq!(
        c.record_ai_day(ai(&utc_day(T0)), T0 + DAY),
        Some(RecordOutcome::Queued)
    );
    bodies.extend(drain(&mut c, T0 + DAY));
    for body in &bodies {
        let v: Value = serde_json::from_str(body).unwrap();
        match v["event"].as_str() {
            Some(event) => {
                validate_usage_payload(body).unwrap();
                let keys: Vec<&String> = v["data"].as_object().unwrap().keys().collect();
                let mut listed: Vec<String> = spec()["events"][event]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|k| k.as_str().unwrap().to_owned())
                    .collect();
                listed.sort();
                assert_eq!(keys, listed.iter().collect::<Vec<_>>(), "{event}");
            }
            None => validate_usage_control_body(body).unwrap(),
        }
    }
    // The stored tally round-trips.
    assert_eq!(UsageTally::load(Some(&tally)).to_json(), tally);
    if std::env::var_os("KOHBOR_PRINT_BODIES").is_some() {
        for body in &bodies {
            println!("BODY {body}");
        }
    }
}

#[test]
fn unknown_fields_and_impossible_values_are_refused() {
    let id = "0".repeat(32);
    let ok = build_usage_payload(
        &UsageEvent {
            context: context(),
            data: UsageData::AiUsageDay(Box::new(ai("2026-12-24"))),
        },
        "2026-12-24T10:00Z",
        &id,
        1,
    )
    .unwrap();
    for (from, to) in [
        ("\"model\":\"other\"", "\"model\":\"my-model\""),
        ("\"calls_failed\":1", "\"calls_failed\":7"),
        ("\"day\":\"2026-12-24\"", "\"day\":\"2026-02-30\""),
        ("\"day\":", "\"question\":\"hi\",\"day\":"),
        ("\"calls\":6", "\"calls\":4"),
        ("\"channel\":\"alpha\"", "\"channel\":\"nightly\""),
    ] {
        let bad = ok.replace(from, to);
        assert_ne!(bad, ok, "{from}");
        assert!(validate_usage_payload(&bad).is_err(), "{to}");
    }
}

#[test]
fn switching_off_drops_counts_and_delete_rotates_the_id() {
    let mut c = on();
    c.start_run(T0, true);
    drain(&mut c, T0);
    c.add_page_seconds(Page::Packs, 40, T0);
    let before = c.engine().installation_id().to_owned();
    c.revoke(true, T0 + 1);
    assert_eq!(c.tally(), &UsageTally::default());
    let bodies = drain(&mut c, T0 + 2);
    assert_eq!(bodies.len(), 1);
    assert!(bodies[0].contains("\"kind\":\"delete\"") && bodies[0].contains("P-USAGE"));
    assert_ne!(c.engine().installation_id(), before);
}

#[test]
fn consent_is_not_shared_between_purposes() {
    let mut health = Measure::new(
        Persisted::load(None, random_installation_id),
        Limits::default(),
        retention(),
        Box::new(random_installation_id),
    );
    health.grant(T0).unwrap();
    let stored = health.persisted().to_json();
    let mut usage = UsageCollector::open(Some(&stored), None, context(), retention());
    assert!(!usage.engine().is_on());
    assert_ne!(usage.engine().installation_id(), health.installation_id());

    let mut c = on();
    let stored = c.engine().persisted().to_json();
    let mut again = UsageCollector::open(Some(&stored), None, context(), retention());
    assert!(again.engine().is_on());
    let taken = Persisted::load(Some(&stored), random_installation_id);
    assert_ne!(taken.installation_id(), c.engine().installation_id());
}

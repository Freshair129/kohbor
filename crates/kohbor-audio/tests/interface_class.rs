//! C6 "interface sound": the sixth class against the schema (slice B-1, written before the
//! implementation). Red by compile error until B-2 adds the sixth `AudioClass` variant. The variant
//! name is the lead's decision and is written in `common/interface.rs` only.
mod common;
#[path = "common/interface.rs"]
mod interface;
use interface::{every_c6_decision, C6, C6_LOG_STRING};

fn schema() -> String {
    common::schema("audio-outcome.schema.json").replace('\r', "")
}

#[test]
fn c6_log_string_is_not_a_schema_audio_class() {
    let values = common::enum_values(&schema(), "audio_class");
    assert_eq!(C6.as_str(), C6_LOG_STRING);
    assert!(
        !values.iter().any(|v| v == C6.as_str()),
        "the C6 log string is never a schema value"
    );
}

#[test]
fn every_c6_reason_is_a_value_of_the_schema_outcome_enum() {
    let values = common::enum_values(&schema(), "outcome");
    for (label, decision) in every_c6_decision() {
        assert!(
            values.iter().any(|v| v == decision.outcome.as_str()),
            "{label}: {} is not an existing outcome value",
            decision.outcome.as_str()
        );
    }
}

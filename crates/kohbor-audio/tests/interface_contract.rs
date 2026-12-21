//! C6 "interface sound": contract rules (slice B-1, tests written before the implementation).
//!
//! DEC-VOICE-ORB-O5-O8-20261220 O-8: a C6 sound has no audio outcome record, its outcome reason is
//! only a closed name in a log line, and `contracts/audio-outcome.schema.json` gets no `interface`
//! value and no version bump. Checks are structural (values of the enums, the schema version, the
//! spec table, the `Outcome` type); the schema file is NOT hashed, so an unrelated schema edit does
//! not fail them.
//!
//! Every test here is a regression guard: it names no sixth class, compiles and passes today, and
//! must keep passing after B-2. The tests that need the sixth class are in `interface_class.rs`.
mod common;
use kohbor_audio::Outcome;
use std::path::Path;

/// The closed set of outcome reason names (EVENT-AUDIO-SPEC section 5).
const SPEC_REASONS: [&str; 14] = [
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

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn sorted(mut values: Vec<String>) -> Vec<String> {
    values.sort();
    values
}

fn spec_reasons() -> Vec<String> {
    SPEC_REASONS.map(str::to_owned).to_vec()
}

/// Reason names in the first column of the section 5 table of EVENT-AUDIO-SPEC.
fn spec_table_reason_names() -> Vec<String> {
    let spec = std::fs::read_to_string(root().join("../../docs/design/EVENT-AUDIO-SPEC.md"))
        .expect("read EVENT-AUDIO-SPEC.md");
    let start = spec
        .find("## 5. Outcome reasons")
        .expect("section 5 heading");
    let rest = &spec[start..];
    let end = rest
        .find("### Local match recap")
        .expect("end of section 5");
    rest[..end]
        .lines()
        .filter(|line| line.starts_with("| `"))
        .map(|line| {
            let name = &line[3..];
            name[..name.find('`').expect("closing backtick")].to_owned()
        })
        .collect()
}

fn schema() -> String {
    common::schema("audio-outcome.schema.json").replace('\r', "")
}

// ---- (8) the schema gets nothing for C6 ----------------------------------------------------

#[test]
fn regression_schema_audio_class_values_contain_no_interface_value() {
    assert_eq!(
        sorted(common::enum_values(&schema(), "audio_class")),
        sorted(
            ["critical", "correction", "notice", "ordinary", "voice"]
                .map(str::to_owned)
                .to_vec()
        ),
        "audio_class keeps exactly its five values: a C6 sound has no outcome record"
    );
}

#[test]
fn regression_schema_outcome_values_are_the_closed_set_and_version_is_unchanged() {
    assert_eq!(
        sorted(common::enum_values(&schema(), "outcome")),
        sorted(spec_reasons()),
        "no new outcome value for C6"
    );
    let compact: String = schema().chars().filter(|c| !c.is_whitespace()).collect();
    assert!(
        compact.contains("\"schema_version\":{\"const\":\"1.1.0\"}"),
        "schema_version stays 1.1.0: no minor version for C6"
    );
}

// ---- (7) the reason names are the closed set ------------------------------------------------

#[test]
fn regression_spec_reason_table_is_the_closed_set_of_fourteen() {
    assert_eq!(
        sorted(spec_table_reason_names()),
        sorted(spec_reasons()),
        "EVENT-AUDIO-SPEC section 5 changed; a new reason name needs an owner decision"
    );
}

#[test]
fn regression_outcome_type_is_the_closed_set_of_fourteen() {
    // Exhaustive match: adding a variant (a new reason name) stops this from compiling, and the
    // string list below must then change with an owner decision.
    fn name(outcome: Outcome) -> &'static str {
        match outcome {
            Outcome::Admitted => "admitted",
            Outcome::Preempted => "preempted",
            Outcome::Unmapped => "unmapped",
            Outcome::InvalidMedia => "invalid_media",
            Outcome::Inert => "inert",
            Outcome::NotVoiced => "not_voiced",
            Outcome::DetectorUnavailable => "detector_unavailable",
            Outcome::StaleSession => "stale_session",
            Outcome::SupersededRevision => "superseded_revision",
            Outcome::CriticalActive => "critical_active",
            Outcome::ChannelBusy => "channel_busy",
            Outcome::LowerRankSameTick => "lower_rank_same_tick",
            Outcome::Cooldown => "cooldown",
            Outcome::Muted => "muted",
        }
    }
    let all = [
        Outcome::Admitted,
        Outcome::Preempted,
        Outcome::Unmapped,
        Outcome::InvalidMedia,
        Outcome::Inert,
        Outcome::NotVoiced,
        Outcome::DetectorUnavailable,
        Outcome::StaleSession,
        Outcome::SupersededRevision,
        Outcome::CriticalActive,
        Outcome::ChannelBusy,
        Outcome::LowerRankSameTick,
        Outcome::Cooldown,
        Outcome::Muted,
    ];
    for outcome in all {
        assert_eq!(outcome.as_str(), name(outcome));
    }
    assert_eq!(all.map(|o| o.as_str().to_owned()).to_vec(), spec_reasons());
}

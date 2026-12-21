mod common;
#[path = "common/interface.rs"]
mod interface;
use kohbor_audio::{AudioClass, Outcome, PlaybackId};
#[test]
fn outcome_values_match_schema() {
    let mut expected = common::enum_values(&common::schema("audio-outcome.schema.json"), "outcome");
    let variants = [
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
    let mut actual: Vec<_> = variants.iter().map(|v| v.as_str().to_string()).collect();
    actual.sort();
    expected.sort();
    assert_eq!(actual, expected);
}
#[test]
fn class_values_match_schema() {
    let mut expected =
        common::enum_values(&common::schema("audio-outcome.schema.json"), "audio_class");
    let mut actual: Vec<_> = [
        AudioClass::Critical,
        AudioClass::Correction,
        AudioClass::Notice,
        AudioClass::Ordinary,
        AudioClass::Voice,
    ]
    .iter()
    .map(|v| v.as_str().to_string())
    .collect();
    actual.sort();
    expected.sort();
    assert_eq!(actual, expected);
}
#[test]
fn admitted_decisions_have_contract_fields_for_each_class() {
    for class in [
        AudioClass::Critical,
        AudioClass::Correction,
        AudioClass::Notice,
        AudioClass::Ordinary,
        AudioClass::Voice,
    ] {
        let mut owner = common::owner();
        let decision = owner.request(0, common::request(class)).unwrap();
        assert_eq!(decision.outcome, Outcome::Admitted, "{class:?}");
        if class == AudioClass::Voice {
            assert_eq!(decision.package_revision, None, "{class:?}");
            assert_eq!(decision.event_type, None, "{class:?}");
        } else {
            assert_eq!(decision.package_revision, Some(1), "{class:?}");
            let event = decision
                .event_type
                .as_deref()
                .expect("non-voice event_type");
            let mut bytes = event.bytes();
            assert!(
                (1..=80).contains(&event.len())
                    && bytes.next().is_some_and(|b| b.is_ascii_lowercase())
                    && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                "{class:?}: {event}"
            );
        }
    }
}
// Ten digits is a minimum width; larger u64 identities must still match the schema pattern.
#[test]
fn playback_ids_match_pattern() {
    for id in [1, 9_999_999_999, u64::MAX] {
        let s = PlaybackId(id).to_contract_id();
        assert!(
            (8..=64).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
            "id {id}: {s}"
        );
        if id == 1 {
            assert_eq!(s, "pb_0000000001");
        }
    }
}
#[test]
fn production_source_has_no_forbidden_dependencies_or_operations() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let mut in_dependencies = false;
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap().trim();
        if line.starts_with('[') {
            in_dependencies = line.contains("dependencies");
            assert!(
                !in_dependencies || line == "[dependencies]",
                "dependency section: {line}"
            );
        } else if in_dependencies {
            assert!(line.is_empty(), "dependency: {line}");
        }
    }
    for entry in std::fs::read_dir(root.join("src")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("rs") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        // Strip comments, including nested block comments, before checking tokens.
        let mut code = String::new();
        let mut chars = src.chars().peekable();
        let mut depth = 0usize;
        let mut line = false;
        while let Some(c) = chars.next() {
            if line {
                if c == '\n' {
                    line = false;
                    code.push('\n');
                }
                continue;
            }
            if depth > 0 {
                if c == '/' && chars.peek() == Some(&'*') {
                    chars.next();
                    depth += 1;
                } else if c == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    depth -= 1;
                }
                continue;
            }
            if c == '/' && chars.peek() == Some(&'/') {
                chars.next();
                line = true;
            } else if c == '/' && chars.peek() == Some(&'*') {
                chars.next();
                depth = 1;
            } else {
                code.push(c);
            }
        }
        let compact: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        for forbidden in [
            "std::fs",
            "std::net",
            "std::thread",
            "std::time::Instant",
            "SystemTime",
            "std::process",
            "unsafe",
            "Mutex",
            "RwLock",
            "mpsc",
            "channel(",
            "sync_channel(",
        ] {
            assert!(
                !compact.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
}

/// C6 "interface sound" contract rules (slice B-1; DEC-VOICE-ORB-O5-O8-20261220 O-8).
///
/// A C6 sound has no audio outcome record, its outcome reason is only a closed name in a log line,
/// and `contracts/audio-outcome.schema.json` gets no `interface` value and no version change. Tests
/// marked REGRESSION already hold today and must keep holding after B-2; the others name the
/// missing sixth class and are red by compile error (marked COMPILE-RED) or by assertion
/// (marked ASSERT-RED) until B-2.
mod interface_sound_contract {
    use crate::interface::{enum_variants, every_c6_decision, sha256_hex, sha256_hex_lf};
    use kohbor_audio::{AudioClass, Outcome};
    use std::path::Path;

    /// SHA-256 of `contracts/audio-outcome.schema.json` (LF-normalised) at the base commit 61debf82
    /// of this slice: schema_version 1.1.0, `audio_class` of five values.
    const SCHEMA_SHA256_LF: &str =
        "b6ac20f7d160223dddbf59f60c94062a8550ae54cb801352b9dead3e376c8f4c";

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

    fn spec_reason_names() -> Vec<String> {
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

    // ---- helper self-check ------------------------------------------------------------------

    #[test]
    fn regression_sha256_helper_matches_known_answers() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Two blocks: the 56-byte message of FIPS 180-2.
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(sha256_hex_lf(b"a\r\nb\r\n"), sha256_hex(b"a\nb\n"));
    }

    // ---- (8) the schema is untouched; no interface value; no record ---------------------------

    #[test]
    fn regression_audio_outcome_schema_is_byte_for_byte_unchanged() {
        let bytes = std::fs::read(root().join("../../contracts/audio-outcome.schema.json"))
            .expect("read audio-outcome.schema.json");
        assert_eq!(
            sha256_hex_lf(&bytes),
            SCHEMA_SHA256_LF,
            "contracts/audio-outcome.schema.json changed: a C6 sound has no audio outcome record \
             and the schema gets no change for it (DEC-VOICE-ORB-O5-O8-20261220 O-8)"
        );
    }

    #[test]
    fn regression_schema_has_no_interface_value_and_no_version_bump() {
        let text = super::common::schema("audio-outcome.schema.json").replace('\r', "");
        assert_eq!(
            sorted(super::common::enum_values(&text, "audio_class")),
            sorted(
                ["critical", "correction", "notice", "ordinary", "voice"]
                    .map(str::to_owned)
                    .to_vec()
            ),
            "audio_class keeps exactly its five values"
        );
        assert!(
            !text.to_ascii_lowercase().contains("interface"),
            "the word `interface` must not appear anywhere in the schema"
        );
        assert!(
            text.contains("\"schema_version\": {\n      \"const\": \"1.1.0\"\n    }"),
            "schema_version stays 1.1.0 (no minor version for C6)"
        );
    }

    #[test]
    fn compile_red_interface_log_string_is_not_a_schema_audio_class() {
        let text = super::common::schema("audio-outcome.schema.json");
        let values = super::common::enum_values(&text, "audio_class");
        assert_eq!(AudioClass::Interface.as_str(), "interface");
        assert!(
            !values.iter().any(|v| v == AudioClass::Interface.as_str()),
            "`interface` is a log string only, never a schema value"
        );
    }

    #[test]
    fn compile_red_every_c6_reason_is_a_value_of_the_schema_outcome_enum() {
        // The reasons are existing names; C6 adds none (a schema `outcome` value would be a bump).
        let text = super::common::schema("audio-outcome.schema.json");
        let values = super::common::enum_values(&text, "outcome");
        for (label, decision) in every_c6_decision() {
            assert!(
                values.iter().any(|v| v == decision.outcome.as_str()),
                "{label}: {} is not an existing outcome value",
                decision.outcome.as_str()
            );
        }
    }

    // ---- (7) the reason names are the closed set -----------------------------------------------

    #[test]
    fn regression_spec_reason_table_is_the_closed_set_of_fourteen() {
        assert_eq!(
            sorted(spec_reason_names()),
            sorted(SPEC_REASONS.map(str::to_owned).to_vec()),
            "EVENT-AUDIO-SPEC section 5 table changed; a new reason name needs an owner decision"
        );
        assert_eq!(
            sorted(super::common::enum_values(
                &super::common::schema("audio-outcome.schema.json"),
                "outcome"
            )),
            sorted(SPEC_REASONS.map(str::to_owned).to_vec())
        );
    }

    #[test]
    fn regression_outcome_enum_in_source_has_no_invented_reason() {
        let src = std::fs::read_to_string(root().join("src/owner.rs")).expect("read owner.rs");
        assert_eq!(
            enum_variants(&src, "Outcome"),
            [
                "Admitted",
                "Preempted",
                "Unmapped",
                "InvalidMedia",
                "Inert",
                "NotVoiced",
                "DetectorUnavailable",
                "StaleSession",
                "SupersededRevision",
                "CriticalActive",
                "ChannelBusy",
                "LowerRankSameTick",
                "Cooldown",
                "Muted",
            ]
            .map(str::to_owned)
            .to_vec(),
            "`Outcome` must stay the closed set; C6 reuses these names and adds none"
        );
        let names: Vec<_> = [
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
        ]
        .iter()
        .map(|o| o.as_str().to_owned())
        .collect();
        assert_eq!(names, SPEC_REASONS.map(str::to_owned).to_vec());
    }

    // ---- naming of the sixth class (assumption, see common/interface.rs) -----------------------

    #[test]
    fn assert_red_audio_class_has_the_sixth_variant_named_interface() {
        let src = std::fs::read_to_string(root().join("src/owner.rs")).expect("read owner.rs");
        assert_eq!(
            enum_variants(&src, "AudioClass"),
            ["Critical", "Correction", "Notice", "Ordinary", "Voice", "Interface"]
                .map(str::to_owned)
                .to_vec(),
            "AudioClass is C1..C6 in priority order, the sixth named `Interface` (naming assumption)"
        );
        let compact: String = src.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(
            compact.contains("AudioClass::Interface=>\"interface\""),
            "AudioClass::as_str maps Interface to the log string `interface`"
        );
    }
}

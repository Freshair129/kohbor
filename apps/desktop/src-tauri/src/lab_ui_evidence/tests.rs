use super::budget::{
    BudgetConfig, BudgetEvent, BudgetOutcome, BudgetState, MonotonicClock, SkipReason,
    TriggerRequest, AUTO_SET_CAP, MANUAL_SET_CAP, RUN_BYTE_CAP, TOTAL_BYTE_CAP,
};
use super::ids::{ArtifactId, EvidenceId, IdError, RandomError, RandomSource, RoleSlug, RunId};
use super::index::{sha256, verify_chain, ChainBreakReason, ChainVerification, IndexWriter};
use super::ledger::{CapDecision, CapLedger, DEFAULT_RUN_CAP_BYTES, DEFAULT_TOTAL_CAP_BYTES};
use super::model::{
    BuildFeatures, BuildProfile, BuildRecord, ConfigRecord, ExeSha256State, IndexLine,
    LedgerStopReason, LogRecord, MachineRecord, Nullable, PriorRunRecord, RunRecord,
    SwitchEnvironment, SwitchesRecord, Topology, TopologyClass, TriggerKind, TriggerRecord,
    TriggerSource, UiEvidenceEnabledBy, EVIDENCE_TEXT, REDACTION_TEXT,
};
use serde_json::{json, Value};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const RUN: &str = "20261220T061958Z-uie-7c1a92fc6-k3f9q";
const UTC: &str = "2026-12-20T06:19:58.204Z";
static NEXT_TEMP: AtomicU64 = AtomicU64::new(1);

struct FixedRandom;

impl RandomSource for FixedRandom {
    fn fill_bytes(&self, output: &mut [u8]) -> Result<(), RandomError> {
        for (index, byte) in output.iter_mut().enumerate() {
            *byte = u8::try_from(index).map_err(|_| RandomError)?;
        }
        Ok(())
    }
}

struct FakeClock(Cell<u64>);

impl MonotonicClock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.0.get()
    }
}

fn request(
    kind: TriggerKind,
    key: Option<&str>,
    transition: Option<(&str, &str)>,
    fired_ms: u64,
    worst_case_bytes: u64,
) -> TriggerRequest {
    let source = match kind {
        TriggerKind::IdleHeadlineChanged
        | TriggerKind::LiveLayoutChanged
        | TriggerKind::PopoverOpened => TriggerSource::Renderer,
        TriggerKind::Manual => TriggerSource::Manual,
        TriggerKind::Interval => TriggerSource::Timer,
        _ => TriggerSource::Host,
    };
    TriggerRequest {
        trigger: TriggerRecord {
            kind,
            source,
            fired_mono_ms: fired_ms,
            detail: BTreeMap::new(),
        },
        dedupe_key: key.map(str::to_owned),
        transition: transition.map(|(from, to)| (from.to_owned(), to.to_owned())),
        worst_case_bytes,
    }
}

fn settle_and_save(mut state: BudgetState, now_ms: u64, settle_ms: u64) -> BudgetState {
    state = state
        .advance(now_ms.saturating_add(settle_ms).saturating_add(1))
        .state;
    while state.active.is_some() {
        state = state.saved(1).state;
    }
    state
}

fn fixture(name: &str) -> Value {
    match name {
        "set-manual-capture.json" => {
            serde_json::from_str(include_str!("fixtures/set-manual-capture.json")).unwrap()
        }
        "set-one-monitor-draft-exclusive-fullscreen.json" => serde_json::from_str(include_str!(
            "fixtures/set-one-monitor-draft-exclusive-fullscreen.json"
        ))
        .unwrap(),
        "set-two-monitor-idle-board.json" => {
            serde_json::from_str(include_str!("fixtures/set-two-monitor-idle-board.json")).unwrap()
        }
        _ => panic!("unknown test fixture"),
    }
}

fn set_validator() -> jsonschema::Validator {
    let defs: Value = serde_json::from_str(include_str!("schema/defs.json")).unwrap();
    let schema: Value = serde_json::from_str(include_str!("schema/set.json")).unwrap();
    let registry = jsonschema::Registry::new()
        .add("https://kohbor.invalid/kohbor-lab-ui-evidence/1/defs", defs)
        .unwrap()
        .prepare()
        .unwrap();
    jsonschema::options()
        .with_registry(&registry)
        .with_base_uri("https://kohbor.invalid/")
        .build(&schema)
        .unwrap()
}

fn temp_path(label: &str) -> PathBuf {
    let sequence = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "kohbor-ui-evidence-{label}-{}-{sequence}",
        std::process::id()
    ))
}

fn append_test_lines() -> (Vec<u8>, RunId, String, String) {
    let run_id = RunId::parse(RUN).unwrap();
    let run_hash = "a".repeat(64);
    let mut writer = IndexWriter::new(Vec::new(), run_id.clone(), run_hash.clone()).unwrap();
    let first = IndexLine::RunStarted {
        v: 1,
        n: 1,
        run_id: run_id.clone(),
        at_utc: UTC.to_owned(),
        mono_ms: 0,
        prev_sha256: run_hash.clone(),
        run_json_sha256: run_hash.clone(),
    };
    let first_hash = writer.append(&first).unwrap();
    let second = IndexLine::CapturePaused {
        v: 1,
        n: 2,
        run_id: run_id.clone(),
        at_utc: "2026-12-20T06:20:00.000Z".to_owned(),
        mono_ms: 2_000,
        prev_sha256: first_hash.clone(),
        by: super::model::IndexPauseBy::Owner,
    };
    let second_hash = writer.append(&second).unwrap();
    (writer.into_inner(), run_id, first_hash, second_hash)
}

#[test]
fn a2_ids_parse_display_and_generated_values_follow_the_grammar() {
    let examples = [
        RUN,
        "20261220T061958Z-uie-7c1a92fc6-dirty-k3f9q",
        "20261220T061958Z-uie-nosha-k3f9q",
    ];
    for example in examples {
        let parsed = RunId::parse(example).unwrap();
        assert_eq!(parsed.to_string(), example);
        assert_eq!(RunId::parse(&parsed.to_string()).unwrap(), parsed);
    }
    let evidence = EvidenceId::parse("20261220T061958Z-uie-7c1a92fc6-k3f9q.e0007").unwrap();
    assert_eq!(evidence.to_string(), format!("{RUN}.e0007"));
    let artifact = ArtifactId::parse(&format!("{evidence}.dota-monitor")).unwrap();
    assert_eq!(artifact.to_string(), format!("{evidence}.dota-monitor"));
    assert_eq!(artifact.role(), RoleSlug::DotaMonitor);

    let generated = RunId::new("20261220T061958Z", Some("7c1a92fc6"), true, &FixedRandom).unwrap();
    assert_eq!(
        generated.as_str(),
        "20261220T061958Z-uie-7c1a92fc6-dirty-01234"
    );
    assert!(RunId::new("20261220T061958Z", None, false, &FixedRandom)
        .unwrap()
        .as_str()
        .contains("-uie-nosha-"));
    assert!(EvidenceId::parse(&format!("{RUN}.e1000000")).is_err());
}

#[test]
fn a2_invalid_id_shapes_uppercase_hex_and_path_text_are_rejected() {
    for invalid in [
        "2026T061958Z-uie-7c1a92fc6-k3f9q",
        "20261220T061958Z-uie-7C1A92FC6-k3f9q",
        "20261220T061958Z-uie-7c1a92fc6-k3f9q\\file",
        "20261220T061958Z-uie-7c1a92fc6-i3f9q",
        "20261220T061958Z-uie-7c1a92fc6_dirty-k3f9q",
    ] {
        assert!(RunId::parse(invalid).is_err(), "accepted {invalid}");
    }
    assert_eq!(
        RunId::new("20261220T061958Z", Some("7C1A92FC6"), false, &FixedRandom),
        Err(IdError::InvalidBuildSha)
    );
}

#[test]
fn a2_sequence_is_strictly_increasing_and_record_ids_survive_renaming() {
    let run_id = RunId::parse(RUN).unwrap();
    let mut sequence = super::ids::EvidenceSequence::new(run_id);
    let first = sequence.next().unwrap();
    let second = sequence.next().unwrap();
    assert_eq!((first.seq(), second.seq()), (1, 2));
    assert!(first < second);

    let mut value = fixture("set-two-monitor-idle-board.json");
    let original_id = value["evidence_id"].as_str().unwrap().to_owned();
    let original_artifacts: Vec<_> = value["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|artifact| {
            (
                artifact["artifact_id"].as_str().unwrap().to_owned(),
                artifact["sha256"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    value["folder"] = json!("renamed-set");
    for artifact in value["artifacts"].as_array_mut().unwrap() {
        let role = artifact["role"].as_str().unwrap();
        artifact["file"] = json!(format!("renamed-{role}"));
    }
    value.as_object_mut().unwrap().remove("$comment");
    let record: super::model::SetRecord = serde_json::from_value(value).unwrap();
    record.validate().unwrap();
    assert_eq!(record.evidence_id.to_string(), original_id);
    assert_eq!(
        record
            .artifacts
            .iter()
            .map(|artifact| (artifact.artifact_id.to_string(), artifact.sha256.clone()))
            .collect::<Vec<_>>(),
        original_artifacts
    );
}

#[test]
fn a3_fixtures_validate_after_removing_the_schema_mismatched_comment_and_deserialize() {
    let validator = set_validator();
    for name in [
        "set-manual-capture.json",
        "set-one-monitor-draft-exclusive-fullscreen.json",
        "set-two-monitor-idle-board.json",
    ] {
        let mut value = fixture(name);
        assert!(value.get("$comment").is_some());
        assert!(!validator.is_valid(&value));
        value.as_object_mut().unwrap().remove("$comment");
        assert!(validator.is_valid(&value), "schema rejected {name}");
        let record: super::model::SetRecord = serde_json::from_value(value).unwrap();
        record.validate().unwrap();
    }
}

#[test]
fn a3_schema_rejects_independent_shape_and_enum_cases() {
    let validator = set_validator();
    let mut base = fixture("set-two-monitor-idle-board.json");
    base.as_object_mut().unwrap().remove("$comment");
    let mut cases = Vec::new();

    let mut value = base.clone();
    value["unknown_field"] = json!(true);
    cases.push(value);

    let mut value = base.clone();
    value["triggers"][0]["kind"] = json!("made_up");
    cases.push(value);

    let mut value = base.clone();
    value["artifacts"][0]
        .as_object_mut()
        .unwrap()
        .remove("file");
    cases.push(value);

    let mut value = base.clone();
    value["evidence"] = json!("PASS");
    cases.push(value);

    let mut value = base.clone();
    value["evidence_id"] = json!("../../wrong");
    cases.push(value);

    let mut value = base.clone();
    value["mono_ms"] = Value::Null;
    cases.push(value);

    let mut value = base.clone();
    value["unavailable"] = json!([{
        "target": "dota_monitor",
        "reason": "not_a_reason",
        "detail": null
    }]);
    cases.push(value);

    let mut value = base.clone();
    value["artifacts"][0]["role"] = json!("unknown_role");
    cases.push(value);

    let mut value = base.clone();
    value["artifacts"][0]["file"] = Value::Null;
    cases.push(value);

    assert!(cases.len() >= 8);
    for (index, case) in cases.iter().enumerate() {
        assert!(!validator.is_valid(case), "negative case {index} passed");
    }
}

#[test]
fn a3_model_rejects_semantic_pixel_and_availability_conflicts() {
    let mut black = fixture("set-two-monitor-idle-board.json");
    black.as_object_mut().unwrap().remove("$comment");
    black["artifacts"][0]["pixel_check"]["all_black"] = json!(true);
    let record: super::model::SetRecord = serde_json::from_value(black).unwrap();
    assert!(record.validate().is_err());

    let mut single_colour = fixture("set-two-monitor-idle-board.json");
    single_colour.as_object_mut().unwrap().remove("$comment");
    single_colour["artifacts"][0]["pixel_check"]["single_colour"] = json!(true);
    let record: super::model::SetRecord = serde_json::from_value(single_colour).unwrap();
    assert!(record.validate().is_err());

    let mut duplicate = fixture("set-two-monitor-idle-board.json");
    duplicate.as_object_mut().unwrap().remove("$comment");
    duplicate["unavailable"] = json!([{
        "target": "dota_monitor",
        "reason": "encode_failed",
        "detail": null
    }]);
    assert!(set_validator().is_valid(&duplicate));
    let record: super::model::SetRecord = serde_json::from_value(duplicate).unwrap();
    assert!(record.validate().is_err());
}

#[test]
fn fix3_renderer_never_is_null_and_non_never_requires_report_identity() {
    let mut never_value = fixture("set-two-monitor-idle-board.json");
    never_value.as_object_mut().unwrap().remove("$comment");
    never_value["state"]["renderer"]["report_state"] = json!("never");
    let never_record: super::model::SetRecord =
        serde_json::from_value(never_value.clone()).unwrap();
    assert!(never_record.validate().is_err());

    for field in [
        "report_seq",
        "report_age_ms",
        "page",
        "field_kind",
        "idle_headline",
        "layout_mode",
        "arrangement",
        "card_form",
        "card_sections",
        "too_small",
        "second_monitor_setting",
        "pinned_side",
        "popover",
        "measured_box",
        "viewport",
        "phase_seen",
        "host_lost",
        "locale",
    ] {
        never_value["state"]["renderer"][field] = Value::Null;
    }
    let never_record: super::model::SetRecord = serde_json::from_value(never_value).unwrap();
    never_record.validate().unwrap();

    for state in ["fresh", "stale"] {
        for field in ["report_seq", "report_age_ms", "page"] {
            let mut missing_required = fixture("set-two-monitor-idle-board.json");
            missing_required.as_object_mut().unwrap().remove("$comment");
            missing_required["state"]["renderer"]["report_state"] = json!(state);
            missing_required["state"]["renderer"][field] = Value::Null;
            let record: super::model::SetRecord = serde_json::from_value(missing_required).unwrap();
            assert!(
                record.validate().is_err(),
                "accepted missing renderer {field} for {state} report"
            );
        }
    }
}

#[test]
fn a3_model_rejects_unknown_fields_bad_enums_and_paths_too() {
    let mut value = fixture("set-two-monitor-idle-board.json");
    value.as_object_mut().unwrap().remove("$comment");
    value["unknown_field"] = json!(1);
    assert!(serde_json::from_value::<super::model::SetRecord>(value).is_err());

    let mut value = fixture("set-two-monitor-idle-board.json");
    value.as_object_mut().unwrap().remove("$comment");
    value["triggers"][0]["kind"] = json!("no_such_trigger");
    assert!(serde_json::from_value::<super::model::SetRecord>(value).is_err());

    let mut value = fixture("set-two-monitor-idle-board.json");
    value.as_object_mut().unwrap().remove("$comment");
    value["artifacts"][0]["file"] = json!("..\\outside.png");
    let record: super::model::SetRecord = serde_json::from_value(value).unwrap();
    assert!(record.validate().is_err());

    for file in [
        "../outside.png",
        "..\\outside.png",
        "e0007..png",
        "CON.png",
        "com1.png",
        "renamed.",
        "bad$name.png",
        "renamed.png ",
    ] {
        let mut value = fixture("set-two-monitor-idle-board.json");
        value.as_object_mut().unwrap().remove("$comment");
        value["artifacts"][0]["file"] = json!(file);
        let record: super::model::SetRecord = serde_json::from_value(value).unwrap();
        assert!(record.validate().is_err(), "accepted file name {file:?}");
    }

    let mut value = fixture("set-two-monitor-idle-board.json");
    value.as_object_mut().unwrap().remove("$comment");
    value["folder"] = json!("..\\outside");
    let record: super::model::SetRecord = serde_json::from_value(value).unwrap();
    assert!(record.validate().is_err());

    let mut value = fixture("set-two-monitor-idle-board.json");
    value.as_object_mut().unwrap().remove("$comment");
    value["folder"] = json!("NUL");
    let record: super::model::SetRecord = serde_json::from_value(value).unwrap();
    assert!(record.validate().is_err());

    let mut value = fixture("set-two-monitor-idle-board.json");
    value.as_object_mut().unwrap().remove("$comment");
    value["artifacts"][0]["monitor_rect"] = Value::Null;
    assert!(set_validator().is_valid(&value));
    let record: super::model::SetRecord = serde_json::from_value(value).unwrap();
    record.validate().unwrap();

    let mut value = fixture("set-two-monitor-idle-board.json");
    value.as_object_mut().unwrap().remove("$comment");
    value["captured_at_utc"] = json!("2026-13-20T06:19:58.204Z");
    let record: super::model::SetRecord = serde_json::from_value(value).unwrap();
    assert!(record.validate().is_err());
}

#[test]
fn a4_debounce_merges_in_firing_order_and_keeps_the_first_trigger_name() {
    let state = BudgetState::default();
    let clock = FakeClock(Cell::new(0));
    let first = request(TriggerKind::PhaseChanged, Some("none-live-1"), None, 0, 10);
    let state = state.transition_with_clock(first, &clock).state;
    clock.0.set(500);
    let second = request(
        TriggerKind::IdleHeadlineChanged,
        Some("launching-ready"),
        None,
        500,
        20,
    );
    let transition = state.transition_with_clock(second, &clock);
    assert_eq!(transition.outcome, BudgetOutcome::Merged);
    let pending = transition.state.pending.as_ref().unwrap();
    assert_eq!(pending.first_trigger, TriggerKind::PhaseChanged);
    assert_eq!(pending.triggers.len(), 2);
    assert_eq!(pending.triggers[0].kind, TriggerKind::PhaseChanged);
    assert_eq!(pending.triggers[1].kind, TriggerKind::IdleHeadlineChanged);
    assert_eq!(pending.worst_case_bytes, 20);
}

#[test]
fn fix3_pending_merge_growth_is_reserved_against_run_and_total_caps() {
    let prepare_active = |config| {
        let state = BudgetState::with_config(config, 0);
        let first = state.transition(
            request(TriggerKind::PhaseChanged, Some("before-merge"), None, 0, 10),
            0,
        );
        assert_eq!(first.outcome, BudgetOutcome::Scheduled);
        let merged = first.state.transition(
            request(
                TriggerKind::TopologyChanged,
                Some("larger-complete-set"),
                None,
                500,
                80,
            ),
            500,
        );
        assert_eq!(merged.outcome, BudgetOutcome::Merged);
        assert_eq!(merged.state.pending.as_ref().unwrap().worst_case_bytes, 80);
        let active = merged.state.advance(2_501).state;
        assert_eq!(active.active.as_ref().unwrap().worst_case_bytes, 80);
        active
    };

    let run_limited = prepare_active(BudgetConfig {
        auto_spacing_ms: 0,
        run_byte_cap: 100,
        total_byte_cap: 1_000,
        ..BudgetConfig::default()
    });
    let beyond_run =
        run_limited.transition(request(TriggerKind::Manual, None, None, 3_000, 30), 3_000);
    assert!(matches!(
        beyond_run.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::RunBytes,
            ..
        }
    ));
    assert!(beyond_run.state.pending.is_none());

    let total_limited = prepare_active(BudgetConfig {
        auto_spacing_ms: 0,
        run_byte_cap: 1_000,
        total_byte_cap: 100,
        ..BudgetConfig::default()
    });
    let beyond_total =
        total_limited.transition(request(TriggerKind::Manual, None, None, 3_000, 30), 3_000);
    assert!(matches!(
        beyond_total.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::TotalCap,
            ..
        }
    ));
    assert!(beyond_total.state.total_stopped);
    assert!(beyond_total.state.pending.is_none());
}

#[test]
fn a4_dedupe_spacing_and_token_bucket_limits_use_monotonic_time() {
    let mut state = BudgetState::default();
    let event = request(TriggerKind::PopoverOpened, Some("slot-1"), None, 0, 1);
    state = state.transition(event, 0).state;
    state = settle_and_save(state, 1, 0);
    let duplicate = request(TriggerKind::PopoverOpened, Some("slot-1"), None, 2_000, 1);
    let transition = state.transition(duplicate, 2_000);
    assert!(matches!(
        transition.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::Duplicate,
            ..
        }
    ));

    let config = BudgetConfig {
        rate_cap: 100,
        ..BudgetConfig::default()
    };
    let mut state = BudgetState::with_config(config, 0);
    state = state
        .transition(
            request(TriggerKind::DraftScreenChanged, Some("a"), None, 0, 1),
            0,
        )
        .state;
    let too_soon = state.transition(
        request(TriggerKind::TopologyChanged, Some("b"), None, 2_999, 1),
        2_999,
    );
    assert!(matches!(
        too_soon.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::Spacing,
            ..
        }
    ));
    let at_spacing = too_soon.state.transition(
        request(TriggerKind::TopologyChanged, Some("c"), None, 3_000, 1),
        3_000,
    );
    assert_eq!(at_spacing.outcome, BudgetOutcome::Scheduled);

    let config = BudgetConfig {
        auto_spacing_ms: 0,
        rate_cap: 2,
        rate_window_ms: 60_000,
        ..BudgetConfig::default()
    };
    let mut state = BudgetState::with_config(config, 0);
    for (index, now) in [0_u64, 2].into_iter().enumerate() {
        let kind = if index == 0 {
            TriggerKind::PhaseChanged
        } else {
            TriggerKind::TopologyChanged
        };
        state = state
            .transition(request(kind, Some(&format!("k{index}")), None, now, 1), now)
            .state;
        state = settle_and_save(state, now.saturating_add(2), kind.settle_ms());
    }
    let depleted = state.transition(
        request(
            TriggerKind::DraftScreenChanged,
            Some("rate-third"),
            None,
            4,
            1,
        ),
        4,
    );
    assert!(matches!(
        depleted.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::Rate,
            ..
        }
    ));
    let refilled = depleted.state.transition(
        request(
            TriggerKind::DraftScreenChanged,
            Some("rate-refill"),
            None,
            30_000,
            1,
        ),
        30_000,
    );
    assert_eq!(refilled.outcome, BudgetOutcome::Scheduled);
}

#[test]
fn a4_each_trigger_kind_cap_admits_its_limit_and_skips_the_next_event() {
    let kinds = [
        TriggerKind::PhaseChanged,
        TriggerKind::DraftScreenChanged,
        TriggerKind::IdleHeadlineChanged,
        TriggerKind::LiveLayoutChanged,
        TriggerKind::WindowSettled,
        TriggerKind::PopoverOpened,
        TriggerKind::TopologyChanged,
        TriggerKind::StateDisagreement,
        TriggerKind::RendererSilent,
        TriggerKind::Manual,
    ];
    for kind in kinds {
        let limit = kind.per_run_cap();
        let config = BudgetConfig {
            auto_spacing_ms: 0,
            manual_spacing_ms: 0,
            rate_cap: 1_000,
            auto_set_cap: 1_000,
            manual_set_cap: 1_000,
            ..BudgetConfig::default()
        };
        let mut state = BudgetState::with_config(config, 0);
        for index in 0..limit {
            let now = u64::from(index).saturating_mul(100_000);
            let event = request(kind, Some(&format!("key-{index}")), None, now, 1);
            let transition = state.transition(event, now);
            assert_eq!(
                transition.outcome,
                BudgetOutcome::Scheduled,
                "kind {kind:?} item {index}"
            );
            state = settle_and_save(transition.state, now, kind.settle_ms());
        }
        let beyond = state.transition(
            request(kind, Some("one-more"), None, 20_000_000, 1),
            20_000_000,
        );
        assert!(
            matches!(
                beyond.outcome,
                BudgetOutcome::Skipped {
                    reason: SkipReason::KindCap,
                    ..
                }
            ),
            "{kind:?}"
        );
    }
}

#[test]
fn a4_run_auto_manual_and_byte_budgets_are_separate_and_count_skips_once() {
    let config = BudgetConfig {
        auto_set_cap: 1,
        manual_set_cap: 1,
        auto_spacing_ms: 0,
        manual_spacing_ms: 0,
        rate_cap: 100,
        ..BudgetConfig::default()
    };
    let mut state = BudgetState::with_config(config, 0);
    state = state
        .transition(
            request(TriggerKind::PhaseChanged, Some("p1"), None, 0, 1),
            0,
        )
        .state;
    state = settle_and_save(state, 2_000, TriggerKind::PhaseChanged.settle_ms());
    let auto_blocked = state.transition(
        request(TriggerKind::TopologyChanged, Some("p2"), None, 3_000, 1),
        3_000,
    );
    assert!(matches!(
        auto_blocked.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::AutoSets,
            reported_now: true,
            ..
        }
    ));
    let manual = auto_blocked
        .state
        .transition(request(TriggerKind::Manual, None, None, 3_000, 1), 3_000);
    assert_eq!(manual.outcome, BudgetOutcome::Scheduled);
    state = settle_and_save(manual.state, 3_001, 0);
    let manual_blocked =
        state.transition(request(TriggerKind::Manual, None, None, 5_000, 1), 5_000);
    assert!(matches!(
        manual_blocked.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::ManualSets,
            ..
        }
    ));
    let second_auto_skip = manual_blocked.state.transition(
        request(TriggerKind::DraftScreenChanged, Some("p3"), None, 6_000, 1),
        6_000,
    );
    assert!(matches!(
        second_auto_skip.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::AutoSets,
            reported_now: false,
            ..
        }
    ));
    assert_eq!(second_auto_skip.state.skip_count(SkipReason::AutoSets), 2);
    assert_eq!(
        second_auto_skip
            .events
            .iter()
            .filter(|event| matches!(
                event,
                BudgetEvent::SkipReported {
                    reason: SkipReason::AutoSets,
                    ..
                }
            ))
            .count(),
        0
    );

    let config = BudgetConfig {
        auto_spacing_ms: 0,
        rate_cap: 100,
        run_byte_cap: 10,
        ..BudgetConfig::default()
    };
    let state = BudgetState::with_config(config, 0)
        .transition(
            request(TriggerKind::WindowSettled, Some("w1"), None, 0, 6),
            0,
        )
        .state;
    let state = state.advance(1).state.saved(6).state;
    assert_eq!(state.run_bytes, 6);
    let beyond_bytes = state.transition(
        request(TriggerKind::StateDisagreement, Some("d1"), None, 5_000, 10),
        5_000,
    );
    assert!(matches!(
        beyond_bytes.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::RunBytes,
            ..
        }
    ));
}

#[test]
fn a4_default_run_caps_and_manual_spacing_are_enforced_without_crossing_reserves() {
    let config = BudgetConfig {
        auto_spacing_ms: 0,
        rate_cap: 200,
        ..BudgetConfig::default()
    };
    let mut state = BudgetState::with_config(config, 0);
    let batches = [
        (TriggerKind::PhaseChanged, 40_u32),
        (TriggerKind::DraftScreenChanged, 12),
        (TriggerKind::IdleHeadlineChanged, 40),
        (TriggerKind::LiveLayoutChanged, 40),
        (TriggerKind::WindowSettled, 30),
        (TriggerKind::PopoverOpened, 20),
        (TriggerKind::TopologyChanged, 10),
        (TriggerKind::StateDisagreement, 8),
    ];
    let mut number = 0_u64;
    for (kind, count) in batches {
        for item in 0..count {
            let now = number.saturating_mul(2_001);
            let key = format!("automatic-{kind:?}-{item}");
            let transition = state.transition(request(kind, Some(&key), None, now, 1), now);
            assert_eq!(transition.outcome, BudgetOutcome::Scheduled);
            state = transition
                .state
                .advance(now.saturating_add(kind.settle_ms()).saturating_add(1))
                .state;
            state = state.saved(1).state;
            number = number.saturating_add(1);
        }
    }
    assert_eq!(number, AUTO_SET_CAP);
    assert_eq!(state.auto_sets, AUTO_SET_CAP);
    let beyond_auto = state.transition(
        request(
            TriggerKind::RendererSilent,
            Some("automatic-over"),
            None,
            number * 2_001,
            1,
        ),
        number * 2_001,
    );
    assert!(matches!(
        beyond_auto.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::AutoSets,
            ..
        }
    ));

    let mut state = BudgetState::with_config(BudgetConfig::default(), 0);
    state = state
        .transition(request(TriggerKind::Manual, None, None, 0, 1), 0)
        .state;
    state = state.advance(1).state;
    let too_soon = state.transition(request(TriggerKind::Manual, None, None, 500, 1), 500);
    assert!(matches!(
        too_soon.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::Spacing,
            ..
        }
    ));
    let at_spacing = too_soon
        .state
        .transition(request(TriggerKind::Manual, None, None, 1_000, 1), 1_000);
    assert_eq!(at_spacing.outcome, BudgetOutcome::Scheduled);

    let config = BudgetConfig {
        manual_spacing_ms: 0,
        ..BudgetConfig::default()
    };
    let mut state = BudgetState::with_config(config, 0);
    for index in 0..MANUAL_SET_CAP {
        let now = index.saturating_mul(1_001);
        let transition = state.transition(request(TriggerKind::Manual, None, None, now, 1), now);
        assert_eq!(transition.outcome, BudgetOutcome::Scheduled);
        state = transition
            .state
            .advance(now.saturating_add(1))
            .state
            .saved(1)
            .state;
    }
    assert_eq!(state.manual_sets, MANUAL_SET_CAP);
    let beyond_manual = state.transition(
        request(TriggerKind::Manual, None, None, 200_000, 1),
        200_000,
    );
    assert!(matches!(
        beyond_manual.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::ManualSets,
            ..
        }
    ));

    let mut state = BudgetState::default();
    state.run_bytes = RUN_BYTE_CAP - 1;
    let last_run_byte = state.transition(
        request(
            TriggerKind::WindowSettled,
            Some("last-run-byte"),
            None,
            0,
            1,
        ),
        0,
    );
    assert_eq!(last_run_byte.outcome, BudgetOutcome::Scheduled);
    state = last_run_byte.state.advance(1).state.saved(1).state;
    assert_eq!(state.run_bytes, RUN_BYTE_CAP);
    let over_run_bytes = state.transition(
        request(
            TriggerKind::WindowSettled,
            Some("over-run-byte"),
            None,
            5_000,
            1,
        ),
        5_000,
    );
    assert!(matches!(
        over_run_bytes.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::RunBytes,
            ..
        }
    ));

    let mut state = BudgetState::default();
    state.total_bytes = TOTAL_BYTE_CAP - 1;
    let last_total_byte = state.transition(request(TriggerKind::Manual, None, None, 0, 1), 0);
    assert_eq!(last_total_byte.outcome, BudgetOutcome::Scheduled);
    let state = last_total_byte.state.advance(1).state.saved(1);
    assert!(state.state.total_stopped);
    let all_stopped = state
        .state
        .transition(request(TriggerKind::Manual, None, None, 2_000, 1), 2_000);
    assert!(matches!(
        all_stopped.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::TotalCap,
            ..
        }
    ));
}

#[test]
fn a4_flap_guard_emits_one_event_on_the_third_flip_and_suppresses_until_five_minutes() {
    let config = BudgetConfig {
        auto_spacing_ms: 0,
        rate_cap: 100,
        ..BudgetConfig::default()
    };
    let mut state = BudgetState::with_config(config, 0);
    for (key, transition, now) in [("ab", ("idle", "live"), 0), ("ba", ("live", "idle"), 2_000)] {
        state = state
            .transition(
                request(
                    TriggerKind::PhaseChanged,
                    Some(key),
                    Some(transition),
                    now,
                    1,
                ),
                now,
            )
            .state;
    }
    let third = state.transition(
        request(
            TriggerKind::PhaseChanged,
            Some("ab"),
            Some(("idle", "live")),
            4_000,
            1,
        ),
        4_000,
    );
    assert_eq!(third.outcome, BudgetOutcome::Scheduled);
    assert_eq!(
        third
            .events
            .iter()
            .filter(|event| matches!(
                event,
                BudgetEvent::FlapSuppressed {
                    count: 3,
                    suppress_ms: 300_000,
                    ..
                }
            ))
            .count(),
        1
    );
    let fourth = third.state.transition(
        request(
            TriggerKind::PhaseChanged,
            Some("ba-again"),
            Some(("live", "idle")),
            5_000,
            1,
        ),
        5_000,
    );
    assert!(matches!(
        fourth.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::FlapSuppressed,
            ..
        }
    ));
    let mut state = fourth.state;
    while state.active.is_some() {
        state = state.saved(1).state;
    }
    let after_window = state.transition(
        request(
            TriggerKind::PhaseChanged,
            Some("ba-late"),
            Some(("live", "idle")),
            304_001,
            1,
        ),
        304_001,
    );
    assert_eq!(after_window.outcome, BudgetOutcome::Scheduled);
}

#[test]
fn a4_one_in_flight_set_has_a_queue_of_two_then_skips_busy() {
    let mut state = BudgetState::with_config(BudgetConfig::default(), 0);
    state = state
        .transition(request(TriggerKind::Manual, None, None, 0, 1), 0)
        .state;
    state = state.advance(1).state;
    assert!(state.active.is_some());
    for (key, now) in [("q1", 4_000), ("q2", 7_000)] {
        let next = state.transition(
            request(TriggerKind::TopologyChanged, Some(key), None, now, 1),
            now,
        );
        assert_eq!(next.outcome, BudgetOutcome::Scheduled);
        state = next.state.advance(now.saturating_add(1)).state;
    }
    assert_eq!(state.queue.len(), 1);
    assert!(state.pending.is_some());
    let full = state.transition(
        request(TriggerKind::DraftScreenChanged, Some("q3"), None, 10_000, 1),
        10_000,
    );
    assert!(matches!(
        full.outcome,
        BudgetOutcome::Skipped {
            reason: SkipReason::Busy,
            ..
        }
    ));
    assert_eq!(full.state.queue.len(), 2);
}

#[test]
fn a5_total_cap_checks_worst_case_before_write_stops_manual_and_never_deletes() {
    assert_eq!(TOTAL_BYTE_CAP, DEFAULT_TOTAL_CAP_BYTES);
    assert_eq!(RUN_BYTE_CAP, DEFAULT_RUN_CAP_BYTES);
    let run_id = RunId::parse(RUN).unwrap();
    let marker = temp_path("keep-existing");
    fs::write(&marker, b"preserve existing evidence").unwrap();
    let mut ledger = CapLedger::new(UTC.to_owned(), DEFAULT_TOTAL_CAP_BYTES - 10);
    let decision = ledger.check_before_write(&run_id, DEFAULT_RUN_CAP_BYTES, 0, 11, UTC.to_owned());
    assert_eq!(decision, CapDecision::TotalCap);
    assert_eq!(ledger.record().total_bytes, DEFAULT_TOTAL_CAP_BYTES - 10);
    assert_eq!(
        ledger.record().stopped.as_ref().unwrap().reason,
        LedgerStopReason::CapReached
    );
    let manual_attempt =
        ledger.check_before_write(&run_id, DEFAULT_RUN_CAP_BYTES, 0, 1, UTC.to_owned());
    assert_eq!(manual_attempt, CapDecision::AlreadyStopped);
    assert_eq!(fs::read(&marker).unwrap(), b"preserve existing evidence");
    fs::remove_file(marker).unwrap();

    let mut ledger = CapLedger::new(UTC.to_owned(), 100);
    assert_eq!(
        ledger.check_before_write(&run_id, 10, 10, 1, UTC.to_owned()),
        CapDecision::RunCap
    );
    assert!(ledger.record().stopped.as_ref().is_none());
    ledger.reconcile(42);
    assert_eq!(ledger.record().total_bytes, 42);
}

#[test]
fn a5_simulated_folder_total_never_exceeds_cap() {
    let run_id = RunId::parse(RUN).unwrap();
    let mut ledger = CapLedger::new(UTC.to_owned(), DEFAULT_TOTAL_CAP_BYTES - 20);
    for _ in 0..4 {
        let current = ledger.record().total_bytes;
        let decision =
            ledger.check_before_write(&run_id, DEFAULT_RUN_CAP_BYTES, 0, 5, UTC.to_owned());
        if decision == CapDecision::Allowed {
            ledger.record_saved(&run_id, 5, UTC.to_owned()).unwrap();
        } else {
            assert_eq!(decision, CapDecision::TotalCap);
        }
        assert!(ledger.record().total_bytes >= current);
        assert!(ledger.record().total_bytes <= ledger.record().total_cap_bytes);
    }
    assert_eq!(ledger.record().total_bytes, DEFAULT_TOTAL_CAP_BYTES);
    assert_eq!(
        ledger.check_before_write(&run_id, DEFAULT_RUN_CAP_BYTES, 0, 1, UTC.to_owned()),
        CapDecision::AlreadyStopped
    );
}

#[test]
fn a6_index_appends_exact_lines_and_verifies_the_hash_chain() {
    let (bytes, _, _, _) = append_test_lines();
    assert!(bytes.ends_with(b"\n"));
    let path = temp_path("chain-valid");
    fs::write(&path, &bytes).unwrap();
    assert_eq!(
        verify_chain(&path).unwrap(),
        ChainVerification::Verified { lines: 2 }
    );
    fs::remove_file(path).unwrap();

    let run_id = RunId::parse(RUN).unwrap();
    let run_hash = "b".repeat(64);
    let mut writer = IndexWriter::new(Vec::new(), run_id.clone(), run_hash.clone()).unwrap();
    let first = IndexLine::RunStarted {
        v: 1,
        n: 1,
        run_id: run_id.clone(),
        at_utc: UTC.to_owned(),
        mono_ms: 0,
        prev_sha256: run_hash.clone(),
        run_json_sha256: run_hash,
    };
    let prefix_hash = writer.append(&first).unwrap();
    let prefix = writer.into_inner();
    let mut writer = IndexWriter::new(Vec::new(), run_id.clone(), "b".repeat(64)).unwrap();
    writer.append(&first).unwrap();
    let second = IndexLine::RunClosed {
        v: 1,
        n: 2,
        run_id,
        at_utc: "2026-12-20T06:20:00.000Z".to_owned(),
        mono_ms: 2_000,
        prev_sha256: prefix_hash,
        sets: 0,
        bytes: 0,
        skipped_total: BTreeMap::new(),
    };
    writer.append(&second).unwrap();
    let full = writer.into_inner();
    assert_eq!(&full[..prefix.len()], prefix.as_slice());
}

#[test]
fn fix3_complete_json_without_lf_verifies_but_new_writer_refuses_to_continue() {
    let (complete, run_id, _, _) = append_test_lines();
    let first_line_end = complete.iter().position(|byte| *byte == b'\n').unwrap();
    let complete_last_line_without_lf = complete[..first_line_end].to_vec();
    let path = temp_path("chain-complete-without-lf");
    fs::write(&path, &complete_last_line_without_lf).unwrap();

    assert_eq!(
        verify_chain(&path).unwrap(),
        ChainVerification::Verified { lines: 1 }
    );
    let before = fs::read(&path).unwrap();
    assert!(IndexWriter::create(&path, run_id, "a".repeat(64)).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);

    fs::remove_file(path).unwrap();
}

#[test]
fn a6_boxed_set_saved_id_preserves_json_bytes_and_chain_hash() {
    let run_id = RunId::parse(RUN).unwrap();
    let run_hash = "a".repeat(64);
    let mut writer = IndexWriter::new(Vec::new(), run_id.clone(), run_hash.clone()).unwrap();
    let started = IndexLine::RunStarted {
        v: 1,
        n: 1,
        run_id: run_id.clone(),
        at_utc: UTC.to_owned(),
        mono_ms: 0,
        prev_sha256: run_hash.clone(),
        run_json_sha256: run_hash,
    };
    let first_hash = writer.append(&started).unwrap();
    let evidence_id = EvidenceId::parse(&format!("{RUN}.e0007")).unwrap();
    let set_sha256 = "b".repeat(64);
    let saved = IndexLine::SetSaved {
        v: 1,
        n: 2,
        run_id,
        at_utc: UTC.to_owned(),
        mono_ms: 42,
        prev_sha256: first_hash.clone(),
        evidence_id: Box::new(evidence_id.clone()),
        seq: 7,
        folder: "renamed-set".to_owned(),
        set_sha256: set_sha256.clone(),
        trigger: "manual".to_owned(),
        topology_class: "two_monitor_split".to_owned(),
        host_phase: Nullable::some("live".to_owned()),
        idle_headline: None,
        layout: None,
        artifacts: 3,
        unavailable: 0,
        bytes: 123,
        skipped_since_last: BTreeMap::new(),
    };
    let expected = format!(
        r#"{{"type":"set_saved","v":1,"n":2,"run_id":"{}","at_utc":"{}","mono_ms":42,"prev_sha256":"{}","evidence_id":"{}","seq":7,"folder":"renamed-set","set_sha256":"{}","trigger":"manual","topology_class":"two_monitor_split","host_phase":"live","artifacts":3,"unavailable":0,"bytes":123,"skipped_since_last":{{}}}}"#,
        RUN, UTC, first_hash, evidence_id, set_sha256
    );
    let saved_hash = writer.append(&saved).unwrap();
    let bytes = writer.into_inner();
    let first_line_end = bytes.iter().position(|byte| *byte == b'\n').unwrap();
    let saved_line = &bytes[first_line_end + 1..bytes.len() - 1];
    assert_eq!(saved_line, expected.as_bytes());
    assert_eq!(saved_hash, sha256(expected.as_bytes()));
    assert_eq!(
        serde_json::from_slice::<IndexLine>(saved_line).unwrap(),
        saved
    );
}

#[test]
fn fix3_index_folder_labels_reject_unsafe_segments() {
    let run_id = RunId::parse(RUN).unwrap();
    let evidence_id = EvidenceId::parse(&format!("{RUN}.e0007")).unwrap();
    let set_saved = |folder: &str| IndexLine::SetSaved {
        v: 1,
        n: 2,
        run_id: run_id.clone(),
        at_utc: UTC.to_owned(),
        mono_ms: 2_000,
        prev_sha256: "a".repeat(64),
        evidence_id: Box::new(evidence_id.clone()),
        seq: 7,
        folder: folder.to_owned(),
        set_sha256: "b".repeat(64),
        trigger: "manual".to_owned(),
        topology_class: "two_monitor_split".to_owned(),
        host_phase: Nullable::none(),
        idle_headline: None,
        layout: None,
        artifacts: 3,
        unavailable: 0,
        bytes: 123,
        skipped_since_last: BTreeMap::new(),
    };
    let partial_removed = |folder: &str| IndexLine::PartialRemoved {
        v: 1,
        n: 2,
        run_id: run_id.clone(),
        at_utc: UTC.to_owned(),
        mono_ms: 2_000,
        prev_sha256: "a".repeat(64),
        of_run_id: run_id.clone(),
        folder: folder.to_owned(),
    };

    set_saved("renamed-folder").validate().unwrap();
    partial_removed("renamed-folder").validate().unwrap();
    for folder in ["../x", "nested\\folder", "CON", "renamed."] {
        assert!(
            set_saved(folder).validate().is_err(),
            "accepted set_saved folder {folder:?}"
        );
        assert!(
            partial_removed(folder).validate().is_err(),
            "accepted partial_removed folder {folder:?}"
        );
    }
}

#[test]
fn a6_byte_flip_middle_delete_and_swap_report_the_exact_line() {
    let (bytes, _, _, _) = append_test_lines();
    let path = temp_path("chain-damaged");
    let mut flipped = bytes.clone();
    let needle = b"\"mono_ms\":0";
    let at_utc_digit = flipped
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap();
    flipped[at_utc_digit + needle.len() - 1] = b'1';
    fs::write(&path, &flipped).unwrap();
    assert_eq!(
        verify_chain(&path).unwrap(),
        ChainVerification::ChainBroken {
            line: 2,
            reason: ChainBreakReason::PreviousHashMismatch
        }
    );

    let run_id = RunId::parse(RUN).unwrap();
    let run_hash = "c".repeat(64);
    let mut writer = IndexWriter::new(Vec::new(), run_id.clone(), run_hash.clone()).unwrap();
    let first = IndexLine::RunStarted {
        v: 1,
        n: 1,
        run_id: run_id.clone(),
        at_utc: UTC.to_owned(),
        mono_ms: 0,
        prev_sha256: run_hash.clone(),
        run_json_sha256: run_hash,
    };
    let hash1 = writer.append(&first).unwrap();
    let hash2 = writer
        .append(&IndexLine::CapturePaused {
            v: 1,
            n: 2,
            run_id: run_id.clone(),
            at_utc: "2026-12-20T06:20:00.000Z".to_owned(),
            mono_ms: 2_000,
            prev_sha256: hash1,
            by: super::model::IndexPauseBy::Owner,
        })
        .unwrap();
    let third = IndexLine::RunClosed {
        v: 1,
        n: 3,
        run_id,
        at_utc: "2026-12-20T06:20:01.000Z".to_owned(),
        mono_ms: 3_000,
        prev_sha256: hash2,
        sets: 0,
        bytes: 0,
        skipped_total: BTreeMap::new(),
    };
    writer.append(&third).unwrap();
    let complete = writer.into_inner();
    let three_lines: Vec<&[u8]> = complete
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .collect();

    let mut deleted_middle = Vec::new();
    deleted_middle.extend_from_slice(three_lines[0]);
    deleted_middle.push(b'\n');
    deleted_middle.extend_from_slice(three_lines[2]);
    deleted_middle.push(b'\n');
    fs::write(&path, &deleted_middle).unwrap();
    assert_eq!(
        verify_chain(&path).unwrap(),
        ChainVerification::Gap {
            expected: 2,
            found: 3
        }
    );

    let mut swapped = Vec::new();
    for line in [three_lines[0], three_lines[2], three_lines[1]] {
        swapped.extend_from_slice(line);
        swapped.push(b'\n');
    }
    fs::write(&path, &swapped).unwrap();
    assert_eq!(
        verify_chain(&path).unwrap(),
        ChainVerification::Gap {
            expected: 2,
            found: 3
        }
    );
    fs::remove_file(path).unwrap();
}

#[test]
fn a6_each_last_line_truncation_keeps_all_prior_lines_verifiable() {
    let (bytes, _, _, _) = append_test_lines();
    let second_start = bytes
        .iter()
        .enumerate()
        .find(|(_, byte)| **byte == b'\n')
        .unwrap()
        .0
        + 1;
    let path = temp_path("chain-truncated");
    for cut in second_start..bytes.len() {
        fs::write(&path, &bytes[..cut]).unwrap();
        let result = verify_chain(&path).unwrap();
        assert!(
            matches!(
                result,
                ChainVerification::Verified { lines: 1 }
                    | ChainVerification::Verified { lines: 2 }
                    | ChainVerification::TruncatedLastLine {
                        verified_lines: 1,
                        dropped_line: 2
                    }
            ),
            "cut {cut} returned {result:?}"
        );
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn a6_writer_rejects_wrong_line_numbers_without_rewriting_previous_bytes() {
    let run_id = RunId::parse(RUN).unwrap();
    let hash = "d".repeat(64);
    let mut writer = IndexWriter::new(Vec::new(), run_id.clone(), hash.clone()).unwrap();
    let first = IndexLine::RunStarted {
        v: 1,
        n: 1,
        run_id: run_id.clone(),
        at_utc: UTC.to_owned(),
        mono_ms: 0,
        prev_sha256: hash.clone(),
        run_json_sha256: hash,
    };
    writer.append(&first).unwrap();
    let before = writer.into_inner();
    let mut writer = IndexWriter::new(Vec::new(), run_id.clone(), "d".repeat(64)).unwrap();
    writer.append(&first).unwrap();
    let wrong = IndexLine::RunClosed {
        v: 1,
        n: 3,
        run_id,
        at_utc: UTC.to_owned(),
        mono_ms: 0,
        prev_sha256: sha256(&before[..before.len() - 1]),
        sets: 0,
        bytes: 0,
        skipped_total: BTreeMap::new(),
    };
    assert!(writer.append(&wrong).is_err());
    assert_eq!(&writer.into_inner()[..before.len()], before.as_slice());
}

#[test]
fn a6_index_create_does_not_truncate_or_rewrite_an_existing_file() {
    let run_id = RunId::parse(RUN).unwrap();
    let path = temp_path("chain-create-existing");
    fs::write(&path, b"keep these index bytes\n").unwrap();
    let before = fs::read(&path).unwrap();
    assert!(IndexWriter::create(&path, run_id, "e".repeat(64)).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    fs::remove_file(path).unwrap();
}

#[test]
fn a7_run_record_keeps_short_sha_dirty_flag_and_unreadable_exe_as_null() {
    let record = valid_run_record();
    record.validate().unwrap();
    let value = serde_json::to_value(&record).unwrap();
    assert_eq!(value["build"]["git_sha_short"], json!("7c1a92fc6"));
    assert_eq!(value["build"]["git_dirty"], json!(true));
    assert_eq!(value["build"]["exe_sha256"], Value::Null);
    assert_eq!(value["build"]["exe_sha256_state"], json!("unreadable"));
    let round_trip: RunRecord = serde_json::from_value(value).unwrap();
    round_trip.validate().unwrap();
}

fn valid_run_record() -> RunRecord {
    let run_id = RunId::parse("20261220T061958Z-uie-7c1a92fc6-dirty-k3f9q").unwrap();
    RunRecord {
        schema: "kohbor-lab-ui-evidence-run/1".to_owned(),
        schema_version: 1,
        run_id,
        run_kind: "app_launch".to_owned(),
        started_at_utc: UTC.to_owned(),
        started_unix_ms: 1_797_747_598_204,
        build: BuildRecord {
            app_version: "0.1.0".to_owned(),
            git_sha_short: Nullable::some("7c1a92fc6".to_owned()),
            git_dirty: Nullable::some(true),
            source_revision_full: Nullable::none(),
            build_date: Nullable::none(),
            profile: BuildProfile::Debug,
            features: BuildFeatures {
                lab: true,
                demo: false,
            },
            exe_sha256: Nullable::none(),
            exe_sha256_state: ExeSha256State::Unreadable,
            exe_bytes: Nullable::none(),
        },
        machine: MachineRecord {
            machine_tag: Nullable::none(),
            os_build: Nullable::none(),
        },
        log: LogRecord {
            first_log_file: Nullable::none(),
        },
        switches: SwitchesRecord {
            ui_evidence_enabled_by: UiEvidenceEnabledBy::SavedSetting,
            env: SwitchEnvironment {
                kohbor_lab: Nullable::some("1".to_owned()),
                kohbor_lab_debug_clips: Nullable::none(),
                kohbor_lab_ui_evidence: Nullable::none(),
                kohbor_demo: Nullable::none(),
                kohbor_capture: Nullable::none(),
                kohbor_hide_overlays_from_capture: Nullable::none(),
            },
            minimap_recorder_enabled: Nullable::none(),
            debug_clips_enabled: false,
        },
        config: ConfigRecord {
            triggers: BTreeMap::new(),
            total_cap_bytes: TOTAL_BYTE_CAP,
            run_cap_bytes: RUN_BYTE_CAP,
            run_auto_sets: AUTO_SET_CAP,
            run_manual_sets: MANUAL_SET_CAP,
            min_spacing_ms: 3_000,
            skew_limit_ms: 100,
        },
        topology_at_start: Topology {
            class: TopologyClass::Unknown,
            monitor_count: Nullable::none(),
            monitors: Vec::new(),
            topology_seq: 1,
            changed_since_run_start: false,
        },
        prior_run: PriorRunRecord {
            run_id: Nullable::none(),
            closed: Nullable::none(),
        },
        redaction: REDACTION_TEXT.to_owned(),
        privacy: "local only; unredacted frames".to_owned(),
        evidence: EVIDENCE_TEXT.to_owned(),
    }
}

#[test]
fn fix3_run_id_sha_and_dirty_markers_must_match_build_fields() {
    let mut concrete_id_without_build_sha = valid_run_record();
    concrete_id_without_build_sha.build.git_sha_short = Nullable::none();
    concrete_id_without_build_sha.build.git_dirty = Nullable::none();
    assert!(concrete_id_without_build_sha.validate().is_err());

    let mut nosha_id_with_build_sha = valid_run_record();
    nosha_id_with_build_sha.run_id = RunId::parse("20261220T061958Z-uie-nosha-k3f9q").unwrap();
    assert!(nosha_id_with_build_sha.validate().is_err());

    let mut dirty_marker_disagrees = valid_run_record();
    dirty_marker_disagrees.build.git_dirty = Nullable::some(false);
    assert!(dirty_marker_disagrees.validate().is_err());
}

#[test]
fn a8_interval_is_disabled_for_every_configuration_and_never_scheduled() {
    let configs = [
        BudgetConfig {
            auto_spacing_ms: 0,
            ..BudgetConfig::default()
        },
        BudgetConfig {
            auto_spacing_ms: 0,
            auto_set_cap: u64::MAX,
            manual_set_cap: u64::MAX,
            rate_cap: u32::MAX,
            ..BudgetConfig::default()
        },
    ];
    for config in configs {
        let state = BudgetState::with_config(config, 0);
        let transition = state.transition(
            request(TriggerKind::Interval, Some("anything"), None, 0, 1),
            0,
        );
        assert!(matches!(
            transition.outcome,
            BudgetOutcome::Skipped {
                reason: SkipReason::Disabled,
                ..
            }
        ));
        assert_eq!(transition.state.auto_sets, 0);
        assert_eq!(transition.state.manual_sets, 0);
        assert!(transition.state.pending.is_none());
    }
}

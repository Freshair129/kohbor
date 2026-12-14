use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use kohbor_voice::carry_tags::StaticCarryTags;
use kohbor_voice::intent::{
    parse_intent, AliasTable, AskBackReason, Intent, IntentContext, Outcome, ReportSource, Role,
    RoleTags, TargetVia, TimerItem,
};

const ABADDON: &str = "npc_dota_hero_abaddon";
const ANTIMAGE: &str = "npc_dota_hero_antimage";
const AXE: &str = "npc_dota_hero_axe";
const BANE: &str = "npc_dota_hero_bane";

const FIXTURE: &str = r#"{
  "schema": "kohbor.voice-carry-tags/1",
  "build": 7024,
  "min_level": 3,
  "rule_counts": {
    "level_3": 2,
    "level_ge_2": 3,
    "any_level": 4
  },
  "rule": "carry = the hero's Role list contains Carry at Rolelevels >= 3 (Valve's own levels, not tuned)",
  "generated_from": {
    "cooldown_table": "apps/desktop/src/assets/game-data/7.42/cooldowns-b7024.numbers.json",
    "hero_scripts": "owner's extracted dataset, outside the repository",
    "files": [],
    "note": "UNREVIEWED by the owner; Valve-derived tag only; rights review is the owner's"
  },
  "entries": [
    {
      "hero_id": "npc_dota_hero_abaddon",
      "carry": true,
      "source": "valve_role",
      "reviewed": true
    },
    {
      "hero_id": "npc_dota_hero_antimage",
      "carry": true,
      "source": "valve_role",
      "reviewed": true
    },
    {
      "hero_id": "npc_dota_hero_axe",
      "carry": true,
      "source": "valve_role",
      "reviewed": false
    },
    {
      "hero_id": "npc_dota_hero_bane",
      "carry": false,
      "source": "valve_role",
      "reviewed": true
    }
  ]
}"#;

const EMPTY_PLACEHOLDER: &str = r#"{
  "schema": "kohbor.voice-carry-tags/1",
  "build": 7024,
  "min_level": 3,
  "rule_counts": {
    "level_3": 0,
    "level_ge_2": 0,
    "any_level": 0
  },
  "rule": "carry = the hero's Role list contains Carry at Rolelevels >= 3 (Valve's own levels, not tuned)",
  "generated_from": {
    "cooldown_table": "apps/desktop/src/assets/game-data/7.42/cooldowns-b7024.numbers.json",
    "hero_scripts": "owner's extracted dataset, outside the repository",
    "files": [],
    "note": "UNREVIEWED by the owner; Valve-derived tag only; rights review is the owner's"
  },
  "entries": []
}"#;

struct NoAliases;

impl AliasTable for NoAliases {
    fn aliases(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

fn cooldown_ids() -> Vec<String> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path =
        manifest.join("../../apps/desktop/src/assets/game-data/7.42/cooldowns-b7024.numbers.json");
    let text = fs::read_to_string(path).expect("cooldown table should be readable in source tree");
    let ids = text
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("\"hero_id\": \"npc_dota_hero_")
                .and_then(|tail| tail.strip_suffix("\","))
                .map(|suffix| format!("npc_dota_hero_{suffix}"))
        })
        .collect::<Vec<_>>();
    ids
}

fn bundled_ids() -> Vec<String> {
    include_str!("../data/hero-carry-tags.b7024.json")
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("\"hero_id\": \"npc_dota_hero_")
                .and_then(|tail| tail.strip_suffix("\","))
                .map(|suffix| format!("npc_dota_hero_{suffix}"))
        })
        .collect()
}

fn parse_with(tags: &StaticCarryTags, known_enemies: &[String]) -> Outcome {
    let aliases = NoAliases;
    parse_intent(
        "carry ฝั่งนู้น BKB แล้ว",
        &IntentContext {
            aliases: &aliases,
            role_tags: tags,
            known_enemies,
        },
    )
}

#[test]
fn bundled_table_matches_the_per_build_cooldown_hero_set() {
    let expected = cooldown_ids().into_iter().collect::<BTreeSet<_>>();
    let actual = bundled_ids().into_iter().collect::<BTreeSet<_>>();
    assert_eq!(expected.len(), 130);
    assert_eq!(actual, expected);
    assert!(StaticCarryTags::from_json(include_str!("../data/hero-carry-tags.b7024.json")).is_ok());
}

#[test]
fn bundled_entries_have_all_four_keys_and_are_unreviewed() {
    let source = include_str!("../data/hero-carry-tags.b7024.json");
    let entries = source.matches("\"hero_id\": \"npc_dota_hero_").count();
    for key in ["\"hero_id\":", "\"carry\":", "\"source\":", "\"reviewed\":"] {
        assert_eq!(source.matches(key).count(), entries, "entry key {key}");
    }
    assert_eq!(source.matches("\"reviewed\": false").count(), entries);
}

#[test]
fn bundled_unreviewed_tags_never_resolve_a_carry_and_ask_back() {
    let tags = StaticCarryTags::bundled();
    let ids = cooldown_ids();
    assert!(ids.iter().all(|id| !tags.has_role(id, Role::Carry)));
    let known = ids.into_iter().take(5).collect::<Vec<_>>();
    assert_eq!(
        parse_with(&tags, &known),
        Outcome::AskBack {
            reason: AskBackReason::NoCarryKnown,
            candidates: Vec::new(),
        }
    );
}

#[test]
fn reviewed_inline_fixture_resolves_one_or_asks_on_zero_or_many() {
    let tags = StaticCarryTags::from_json(FIXTURE).expect("fixture should parse");
    let single = vec![ABADDON.to_owned()];
    assert_eq!(
        parse_with(&tags, &single),
        Outcome::Intent(Intent::StartEnemyItemTimer {
            item: TimerItem::Bkb,
            hero_id: ABADDON.to_owned(),
            via: TargetVia::RoleCarry,
            source: ReportSource::UserReported,
        })
    );

    let both = vec![ANTIMAGE.to_owned(), ABADDON.to_owned()];
    assert_eq!(
        parse_with(&tags, &both),
        Outcome::AskBack {
            reason: AskBackReason::AmbiguousCarry,
            candidates: vec![ABADDON.to_owned(), ANTIMAGE.to_owned()],
        }
    );

    let neither = vec![BANE.to_owned()];
    assert_eq!(
        parse_with(&tags, &neither),
        Outcome::AskBack {
            reason: AskBackReason::NoCarryKnown,
            candidates: Vec::new(),
        }
    );

    let ignored = vec![AXE.to_owned(), BANE.to_owned()];
    assert!(
        !tags.has_role(AXE, Role::Carry),
        "carry=true without review is ignored"
    );
    assert!(
        !tags.has_role(BANE, Role::Carry),
        "reviewed carry=false stays false"
    );
    assert_eq!(
        parse_with(&tags, &ignored),
        Outcome::AskBack {
            reason: AskBackReason::NoCarryKnown,
            candidates: Vec::new(),
        }
    );
}

#[test]
fn parser_rejects_unknown_schema_order_duplicates_missing_keys_and_bad_booleans() {
    let unknown_line = FIXTURE.replace(
        "  \"entries\": [",
        "  \"unexpected\": true,\n  \"entries\": [",
    );
    let wrong_schema = FIXTURE.replace("kohbor.voice-carry-tags/1", "kohbor.voice-carry-tags/2");
    let temporary = "npc_dota_hero_temporary_id";
    let unsorted = FIXTURE
        .replace(ABADDON, temporary)
        .replace(ANTIMAGE, ABADDON)
        .replace(temporary, ANTIMAGE);
    let duplicate = FIXTURE.replace(ANTIMAGE, ABADDON);
    // `reviewed` is the last field and carries no comma, so drop the `source` line instead.
    let missing_key = FIXTURE.replacen("      \"source\": \"valve_role\",\n", "", 1);
    let bad_boolean = FIXTURE.replacen("\"carry\": true", "\"carry\": yes", 1);

    for (label, source) in [
        ("unknown line", unknown_line),
        ("wrong schema", wrong_schema),
        ("unsorted ids", unsorted),
        ("duplicate ids", duplicate),
        ("missing key", missing_key),
        ("bad boolean", bad_boolean),
    ] {
        assert!(
            StaticCarryTags::from_json(&source).is_err(),
            "accepted {label}"
        );
    }
}

#[test]
fn empty_entries_placeholder_is_a_valid_empty_table() {
    let tags =
        StaticCarryTags::from_json(EMPTY_PLACEHOLDER).expect("empty placeholder should parse");
    assert_eq!(tags.len(), 0);
    assert_eq!(tags.reviewed_count(), 0);
}

#[test]
fn parser_ignores_new_header_fields_before_entries() {
    assert!(StaticCarryTags::from_json(FIXTURE).is_ok());
}

#[test]
fn parser_rejects_document_without_entries_section() {
    let source = EMPTY_PLACEHOLDER
        .split("  \"entries\": [")
        .next()
        .expect("placeholder contains entries header");
    assert!(StaticCarryTags::from_json(source).is_err());
}

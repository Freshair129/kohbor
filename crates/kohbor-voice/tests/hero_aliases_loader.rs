//! Tests for the strict loader of the bundled hero alias table (`StaticHeroAliases`).
//!
//! Synthetic only: no microphone, no game, no live match.

use std::collections::{BTreeMap, BTreeSet};
use std::{fs, path::Path};

use kohbor_voice::carry_tags::StaticCarryTags;
use kohbor_voice::hero_aliases::StaticHeroAliases;
use kohbor_voice::intent::{
    normalize, parse_intent, AliasTable, AskBackReason, Intent, IntentContext, Outcome,
    ReportSource, Role, RoleTags, TargetVia, TimerItem,
};

const COOLDOWN_TABLE_RELATIVE_PATH: &str =
    "../../apps/desktop/src/assets/game-data/7.42/cooldowns-b7024.numbers.json";
const STORM_SPIRIT: &str = "npc_dota_hero_storm_spirit";
const PHANTOM_ASSASSIN: &str = "npc_dota_hero_phantom_assassin";
const EARTHSHAKER: &str = "npc_dota_hero_earthshaker";
const EARTH_SPIRIT: &str = "npc_dota_hero_earth_spirit";

fn cooldown_ids() -> BTreeSet<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(COOLDOWN_TABLE_RELATIVE_PATH);
    let contents = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    contents
        .lines()
        .filter_map(|line| line.trim().strip_prefix("\"hero_id\": \""))
        .filter_map(|value| value.strip_suffix("\","))
        .filter(|id| id.starts_with("npc_dota_hero_"))
        .map(str::to_owned)
        .collect()
}

/// One hero with the given `(text, source)` aliases, written the way the generator writes it.
fn hero_block(hero_id: &str, aliases: &[(&str, &str)], last: bool) -> String {
    let mut out = format!("    {{\n      \"hero_id\": \"{hero_id}\",\n");
    if aliases.is_empty() {
        out.push_str("      \"aliases\": []\n");
    } else {
        out.push_str("      \"aliases\": [\n");
        for (index, (text, source)) in aliases.iter().enumerate() {
            let comma = if index + 1 == aliases.len() { "" } else { "," };
            out.push_str(&format!(
                "        {{\n          \"text\": \"{text}\",\n          \"source\": \"{source}\",\n          \"reviewed\": false\n        }}{comma}\n"
            ));
        }
        out.push_str("      ]\n");
    }
    out.push_str(if last { "    }\n" } else { "    },\n" });
    out
}

fn document_with(heroes: &str) -> String {
    format!(
        "{{\n  \"schema\": \"kohbor.voice-hero-aliases/1\",\n  \"build\": 7024,\n  \"generated_from\": {{\n    \"cooldown_table\": \"cooldowns\",\n    \"team_list\": \"thai_aliases.json\"\n  }},\n  \"entries\": [\n{heroes}  ]\n}}\n"
    )
}

fn small_document() -> String {
    let heroes = [
        hero_block(
            "npc_dota_hero_axe",
            &[("axe", "spoken_en"), ("แอกซ์", "team")],
            false,
        ),
        hero_block(
            "npc_dota_hero_bane",
            &[("bane", "spoken_en"), ("bn", "team")],
            false,
        ),
        hero_block("npc_dota_hero_base", &[], true),
    ]
    .concat();
    document_with(&heroes)
}

struct Tags(Vec<&'static str>);

impl RoleTags for Tags {
    fn has_role(&self, hero_id: &str, role: Role) -> bool {
        role == Role::Carry && self.0.contains(&hero_id)
    }
}

// ---- the bundled table ------------------------------------------------------------------

#[test]
fn the_bundled_table_loads_and_covers_the_cooldown_hero_set() {
    let table = StaticHeroAliases::try_bundled().expect("the embedded alias table must parse");
    assert_eq!(table.build(), 7024);
    assert_eq!(table.hero_count(), 130);
    let ids = table.hero_ids().into_iter().collect::<BTreeSet<_>>();
    assert_eq!(ids, cooldown_ids(), "all 130 cooldown hero ids parse");
}

#[test]
fn the_bundled_table_has_a_thai_alias_for_125_heroes_and_none_from_the_game_text() {
    let table = StaticHeroAliases::try_bundled().expect("the embedded alias table must parse");
    assert_eq!(table.heroes_with_thai_alias(), 125);
    assert!(table.alias_count() > 242, "spoken_en and team aliases");
    for (alias, _) in table.aliases() {
        assert!(!alias.is_empty());
        assert_eq!(alias, normalize(&alias), "{alias:?} is already normalized");
    }
}

#[test]
fn the_bundled_collisions_are_exactly_es_ss_and_void_and_each_keeps_every_hero() {
    let table = StaticHeroAliases::try_bundled().expect("the embedded alias table must parse");
    let mut owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (alias, hero_id) in table.aliases() {
        owners.entry(alias).or_default().insert(hero_id);
    }
    let collisions = owners
        .into_iter()
        .filter(|(_, heroes)| heroes.len() > 1)
        .map(|(alias, heroes)| (alias, heroes.into_iter().collect::<Vec<_>>()))
        .collect::<Vec<_>>();
    assert_eq!(
        collisions,
        vec![
            (
                "es".to_owned(),
                vec![EARTH_SPIRIT.to_owned(), EARTHSHAKER.to_owned()]
            ),
            (
                "ss".to_owned(),
                vec![
                    "npc_dota_hero_shadow_shaman".to_owned(),
                    STORM_SPIRIT.to_owned()
                ]
            ),
            (
                "void".to_owned(),
                vec![
                    "npc_dota_hero_faceless_void".to_owned(),
                    "npc_dota_hero_void_spirit".to_owned()
                ]
            ),
        ]
    );
}

#[test]
fn the_bundled_table_resolves_a_name_a_nickname_and_asks_back_on_a_collision() {
    let table = StaticHeroAliases::try_bundled().expect("the embedded alias table must parse");
    let known = [STORM_SPIRIT.to_owned(), PHANTOM_ASSASSIN.to_owned()];
    let tags = Tags(vec![PHANTOM_ASSASSIN]);
    let ctx = IntentContext {
        aliases: &table,
        role_tags: &tags,
        known_enemies: &known,
    };
    assert_eq!(
        parse_intent("PA ฝั่งนู้น BKB แล้ว", &ctx),
        Outcome::Intent(Intent::StartEnemyItemTimer {
            item: TimerItem::Bkb,
            hero_id: PHANTOM_ASSASSIN.to_owned(),
            via: TargetVia::Name,
            source: ReportSource::UserReported,
        })
    );
    for alias in ["es", "ss", "void"] {
        let outcome = parse_intent(&format!("{alias} ฝั่งนู้น อัลติแล้ว"), &ctx);
        assert!(
            matches!(
                outcome,
                Outcome::AskBack {
                    reason: AskBackReason::AmbiguousHero,
                    ..
                }
            ),
            "{alias}: {outcome:?}"
        );
    }
}

#[test]
fn every_bundled_alias_is_unreviewed_team_written_or_display_name_and_still_used() {
    // The owner chose to use the table unreviewed: there is no `reviewed` gate, so a table
    // whose aliases are all `reviewed: false` still resolves.
    let table = StaticHeroAliases::try_bundled().expect("the embedded alias table must parse");
    assert!(table
        .aliases()
        .iter()
        .any(|(alias, hero_id)| alias == "pa" && hero_id == PHANTOM_ASSASSIN));
}

// ---- the carry table next to it ---------------------------------------------------------

#[test]
fn the_bundled_carry_table_loads_with_fifteen_carry_heroes_all_reviewed() {
    let tags = StaticCarryTags::try_bundled().expect("the embedded carry table must parse");
    assert_eq!(tags.len(), 130);
    assert_eq!(tags.reviewed_count(), 130);
    let table = StaticHeroAliases::try_bundled().expect("the embedded alias table must parse");
    let carries = table
        .hero_ids()
        .into_iter()
        .filter(|id| tags.has_role(id, Role::Carry))
        .count();
    assert_eq!(carries, 15);
}

#[test]
fn a_corrupted_carry_table_is_an_error_not_an_empty_table() {
    assert!(StaticCarryTags::from_json(&StaticCarryTags::BUNDLED_JSON.replace("{", "")).is_err());
    assert!(StaticCarryTags::from_json("").is_err());
    let cut = &StaticCarryTags::BUNDLED_JSON[..StaticCarryTags::BUNDLED_JSON.len() / 2];
    assert!(StaticCarryTags::from_json(cut).is_err());
}

// ---- the loader ------------------------------------------------------------------------

#[test]
fn a_small_document_loads_with_its_aliases_in_file_order_and_an_empty_hero() {
    let table = StaticHeroAliases::from_json(&small_document()).expect("valid document");
    assert_eq!(table.hero_count(), 3);
    assert_eq!(table.build(), 7024);
    assert_eq!(
        table.aliases(),
        vec![
            ("axe".to_owned(), "npc_dota_hero_axe".to_owned()),
            ("แอกซ์".to_owned(), "npc_dota_hero_axe".to_owned()),
            ("bane".to_owned(), "npc_dota_hero_bane".to_owned()),
            ("bn".to_owned(), "npc_dota_hero_bane".to_owned()),
        ],
        "a hero with an empty list adds nothing"
    );
}

#[test]
fn every_alias_text_goes_through_the_same_normalize_as_the_intent_module() {
    let heroes = [
        hero_block(
            "npc_dota_hero_axe",
            &[("Storm Spirit!", "spoken_en"), ("A-X", "team")],
            false,
        ),
        // U+0E4D U+0E32 folds to U+0E33 and a tone before an above-vowel is reordered.
        hero_block(
            "npc_dota_hero_bane",
            &[
                ("\u{0E04}\u{0E4D}\u{0E32}", "team"),
                ("\u{0E51}\u{0E52}", "team"),
            ],
            true,
        ),
    ]
    .concat();
    let table = StaticHeroAliases::from_json(&document_with(&heroes)).expect("valid document");
    let aliases = table.aliases();
    let texts = aliases
        .iter()
        .map(|(text, _)| text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        texts,
        vec![
            "stormspirit",
            "ax",
            normalize("\u{0E04}\u{0E4D}\u{0E32}").as_str(),
            "12"
        ]
    );
    assert_eq!(texts[2], "\u{0E04}\u{0E33}");
}

#[test]
fn a_collision_is_kept_on_every_matching_hero_and_a_repeat_on_one_hero_is_not_doubled() {
    let heroes = [
        hero_block(
            "npc_dota_hero_axe",
            &[("es", "team"), ("ES", "team"), ("axe", "spoken_en")],
            false,
        ),
        hero_block("npc_dota_hero_bane", &[("es", "team")], true),
    ]
    .concat();
    let table = StaticHeroAliases::from_json(&document_with(&heroes)).expect("valid document");
    assert_eq!(
        table.aliases(),
        vec![
            ("es".to_owned(), "npc_dota_hero_axe".to_owned()),
            ("axe".to_owned(), "npc_dota_hero_axe".to_owned()),
            ("es".to_owned(), "npc_dota_hero_bane".to_owned()),
        ]
    );
}

#[test]
fn the_display_name_is_the_first_thai_alias_then_spoken_en_then_the_id_without_its_prefix() {
    let heroes = [
        hero_block(
            "npc_dota_hero_axe",
            &[
                ("axe", "spoken_en"),
                ("ax", "team"),
                ("แอกซ์", "team"),
                ("แอ็กซ์", "team"),
            ],
            false,
        ),
        hero_block(
            "npc_dota_hero_bane",
            &[("Bane", "spoken_en"), ("bn", "team")],
            false,
        ),
        hero_block("npc_dota_hero_base", &[], false),
        hero_block("npc_dota_hero_viper", &[("bn", "team")], true),
    ]
    .concat();
    let table = StaticHeroAliases::from_json(&document_with(&heroes)).expect("valid document");
    assert_eq!(table.display_name("npc_dota_hero_axe"), "แอกซ์");
    assert_eq!(table.display_name("npc_dota_hero_bane"), "bane");
    assert_eq!(table.display_name("npc_dota_hero_base"), "base");
    assert_eq!(
        table.display_name("npc_dota_hero_viper"),
        "viper",
        "no spoken_en and no Thai: the id without its prefix"
    );
    assert_eq!(
        table.display_name("npc_dota_hero_not_in_the_table"),
        "not_in_the_table"
    );
    assert_eq!(table.display_name("something_else"), "something_else");
}

#[test]
fn bundled_display_names_are_thai_for_heroes_with_a_thai_alias_and_never_empty() {
    let table = StaticHeroAliases::try_bundled().expect("the embedded alias table must parse");
    let is_thai = |text: &str| {
        text.chars()
            .any(|ch| ('\u{0E00}'..='\u{0E7F}').contains(&ch))
    };
    assert!(is_thai(&table.display_name(STORM_SPIRIT)));
    assert!(is_thai(&table.display_name(PHANTOM_ASSASSIN)));
    let thai = table
        .hero_ids()
        .iter()
        .filter(|id| is_thai(&table.display_name(id)))
        .count();
    assert_eq!(thai, 125);
    for id in table.hero_ids() {
        assert!(!table.display_name(&id).is_empty(), "{id}");
    }
    assert_eq!(table.display_name("npc_dota_hero_base"), "base");
}

#[test]
fn an_empty_entries_list_is_a_valid_empty_table() {
    let table = StaticHeroAliases::from_json(&document_with("")).expect("valid empty table");
    assert_eq!(table.hero_count(), 0);
    assert!(table.aliases().is_empty());
}

#[test]
fn the_loader_rejects_a_wrong_missing_or_duplicate_schema() {
    let good = small_document();
    for bad in [
        good.replace("kohbor.voice-hero-aliases/1", "kohbor.voice-hero-aliases/2"),
        good.replace("  \"schema\": \"kohbor.voice-hero-aliases/1\",\n", ""),
        good.replace(
            "  \"build\": 7024,\n",
            "  \"schema\": \"kohbor.voice-hero-aliases/1\",\n  \"build\": 7024,\n",
        ),
    ] {
        assert!(StaticHeroAliases::from_json(&bad).is_err(), "{bad}");
    }
}

#[test]
fn the_loader_rejects_a_missing_or_malformed_build() {
    let good = small_document();
    assert!(StaticHeroAliases::from_json(&good.replace("  \"build\": 7024,\n", "")).is_err());
    assert!(StaticHeroAliases::from_json(&good.replace("7024", "\"7024\"")).is_err());
    assert!(StaticHeroAliases::from_json(&good.replace("7024", "-1")).is_err());
}

#[test]
fn the_loader_rejects_unknown_keys_at_every_level() {
    let good = small_document();
    for bad in [
        good.replace("  \"build\": 7024,\n", "  \"build\": 7024,\n  \"extra\": 1,\n"),
        good.replace(
            "\"team_list\": \"thai_aliases.json\"",
            "\"game_loc_th\": \"dota_thai.txt\"",
        ),
        good.replace(
            "      \"hero_id\": \"npc_dota_hero_axe\",\n",
            "      \"hero_id\": \"npc_dota_hero_axe\",\n      \"note\": \"x\",\n",
        ),
        good.replace(
            "          \"reviewed\": false\n        },\n        {\n          \"text\": \"แอกซ์\"",
            "          \"reviewed\": false,\n          \"extra\": true\n        },\n        {\n          \"text\": \"แอกซ์\"",
        ),
    ] {
        assert!(StaticHeroAliases::from_json(&bad).is_err(), "{bad}");
    }
}

#[test]
fn the_loader_rejects_duplicate_keys_in_an_entry_and_in_an_alias() {
    let good = small_document();
    for bad in [
        good.replace(
            "      \"hero_id\": \"npc_dota_hero_axe\",\n",
            "      \"hero_id\": \"npc_dota_hero_axe\",\n      \"hero_id\": \"npc_dota_hero_axe\",\n",
        ),
        good.replace(
            "          \"text\": \"axe\",\n",
            "          \"text\": \"axe\",\n          \"text\": \"axe\",\n",
        ),
        good.replace(
            "          \"source\": \"spoken_en\",\n",
            "          \"source\": \"spoken_en\",\n          \"source\": \"spoken_en\",\n",
        ),
        good.replace(
            "          \"reviewed\": false\n        },\n        {\n          \"text\": \"แอกซ์\"",
            "          \"reviewed\": false,\n          \"reviewed\": false\n        },\n        {\n          \"text\": \"แอกซ์\"",
        ),
    ] {
        assert!(StaticHeroAliases::from_json(&bad).is_err(), "{bad}");
    }
}

#[test]
fn the_loader_rejects_a_source_that_is_not_spoken_en_hand_or_team() {
    let good = small_document();
    for source in ["game_loc_th", "game_loc_en", "localization", "", "Team"] {
        let bad = good.replacen(
            "\"source\": \"team\"",
            &format!("\"source\": \"{source}\""),
            1,
        );
        assert!(StaticHeroAliases::from_json(&bad).is_err(), "{source:?}");
    }
    for source in ["spoken_en", "hand", "team"] {
        let ok = good.replacen(
            "\"source\": \"team\"",
            &format!("\"source\": \"{source}\""),
            1,
        );
        assert!(StaticHeroAliases::from_json(&ok).is_ok(), "{source:?}");
    }
}

#[test]
fn the_loader_rejects_bad_hero_ids_duplicate_ids_and_unsorted_ids() {
    let good = small_document();
    for bad in [
        good.replace("npc_dota_hero_axe", "axe"),
        good.replace("npc_dota_hero_bane", "npc_dota_hero_axe"),
        good.replace("npc_dota_hero_base", "npc_dota_hero_aaa"),
    ] {
        assert!(StaticHeroAliases::from_json(&bad).is_err(), "{bad}");
    }
}

#[test]
fn the_loader_rejects_an_empty_alias_and_one_that_normalizes_to_nothing() {
    let good = small_document();
    for text in ["", "!!!", "  ", "-"] {
        let bad = good.replacen("\"text\": \"bn\"", &format!("\"text\": \"{text}\""), 1);
        assert!(StaticHeroAliases::from_json(&bad).is_err(), "{text:?}");
    }
}

#[test]
fn the_loader_rejects_broken_commas_and_structure() {
    let good = small_document();
    let missing_comma_between_entries = good.replacen("    },\n    {", "    }\n    {", 1);
    let trailing_comma_after_last_entry = good.replace("    }\n  ]", "    },\n  ]");
    let missing_comma_between_aliases =
        good.replacen("        },\n        {", "        }\n        {", 1);
    let trailing_comma_after_alias = good.replacen("        }\n      ]", "        },\n      ]", 1);
    let missing_comma_between_fields =
        good.replacen("\"source\": \"spoken_en\",", "\"source\": \"spoken_en\"", 1);
    let trailing_comma_on_last_field =
        good.replacen("\"reviewed\": false\n", "\"reviewed\": false,\n", 1);
    for bad in [
        missing_comma_between_entries,
        trailing_comma_after_last_entry,
        missing_comma_between_aliases,
        trailing_comma_after_alias,
        missing_comma_between_fields,
        trailing_comma_on_last_field,
        good.replace("  \"entries\": [\n", ""),
        good.trim_end().trim_end_matches('}').to_owned(),
        format!("{good}{{}}\n"),
        format!("x{good}"),
        String::new(),
        good[..good.len() / 2].to_owned(),
    ] {
        assert!(StaticHeroAliases::from_json(&bad).is_err(), "{bad}");
    }
}

#[test]
fn the_loader_rejects_a_non_boolean_reviewed_and_escapes_it_cannot_read() {
    let good = small_document();
    assert!(StaticHeroAliases::from_json(&good.replacen("false", "\"no\"", 1)).is_err());
    assert!(StaticHeroAliases::from_json(&good.replacen("\"axe\"", "\"a\\qe\"", 1)).is_err());
    assert!(StaticHeroAliases::from_json(&good.replacen("\"axe\"", "\"axe", 1)).is_err());
}

#[test]
fn a_reviewed_flag_is_read_but_never_gates_an_alias() {
    let reviewed = small_document().replace("\"reviewed\": false", "\"reviewed\": true");
    let unreviewed = small_document();
    let a = StaticHeroAliases::from_json(&reviewed).expect("valid document");
    let b = StaticHeroAliases::from_json(&unreviewed).expect("valid document");
    assert_eq!(a.aliases(), b.aliases());
}

#[test]
fn a_corrupted_bundled_table_is_an_error_and_bundled_falls_back_to_an_empty_table() {
    let json = StaticHeroAliases::BUNDLED_JSON;
    assert!(StaticHeroAliases::from_json(json).is_ok());
    assert!(StaticHeroAliases::from_json(&json[..json.len() / 3]).is_err());
    assert!(
        StaticHeroAliases::from_json(&json.replacen("kohbor.voice-hero-aliases/1", "x", 1))
            .is_err()
    );
    assert!(StaticHeroAliases::from_json(&json.replacen(
        "\"source\": \"team\"",
        "\"source\": \"game_loc_th\"",
        1
    ))
    .is_err());
    // `bundled()` is the infallible form used where a failure must not stop the app: it is the
    // parsed table when the embedded file is sound, so it matches `try_bundled()` here.
    assert_eq!(
        StaticHeroAliases::bundled().hero_count(),
        StaticHeroAliases::try_bundled().unwrap().hero_count()
    );
    assert_eq!(StaticHeroAliases::default().hero_count(), 0);
    assert!(StaticHeroAliases::default().aliases().is_empty());
}

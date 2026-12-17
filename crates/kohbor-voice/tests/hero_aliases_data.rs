use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use kohbor_voice::intent::{
    normalize, parse_intent, AliasTable, AskBackReason, HeroId, Intent, IntentContext, Outcome,
    PendingCommand, ReportSource, Role, RoleTags, TargetVia, TimerItem,
};

const HERO_ALIASES_JSON: &str = include_str!("../data/hero-aliases.b7024.json");
const STORM_SPIRIT: &str = "npc_dota_hero_storm_spirit";
const PHANTOM_ASSASSIN: &str = "npc_dota_hero_phantom_assassin";
const JUGGERNAUT: &str = "npc_dota_hero_juggernaut";
const SNIPER: &str = "npc_dota_hero_sniper";
const EARTHSHAKER: &str = "npc_dota_hero_earthshaker";
const EARTH_SPIRIT: &str = "npc_dota_hero_earth_spirit";
const BASE: &str = "npc_dota_hero_base";
const TARGET_DUMMY: &str = "npc_dota_hero_target_dummy";
const ALLOWED_SOURCES: &[&str] = &["spoken_en", "hand", "team"];
const COOLDOWN_TABLE_RELATIVE_PATH: &str =
    "../../apps/desktop/src/assets/game-data/7.42/cooldowns-b7024.numbers.json";

#[derive(Debug)]
struct Hero {
    hero_id: String,
    display_name: String,
    aliases: Vec<Alias>,
}

#[derive(Debug)]
struct Alias {
    text: String,
    source: String,
}

#[derive(Debug)]
struct DataAliases(Vec<(String, HeroId)>);

impl AliasTable for DataAliases {
    fn aliases(&self) -> Vec<(String, HeroId)> {
        self.0.clone()
    }
}

#[derive(Clone, Copy)]
struct TestRoleTags;

impl RoleTags for TestRoleTags {
    fn has_role(&self, hero_id: &str, role: Role) -> bool {
        role == Role::Carry && (hero_id == PHANTOM_ASSASSIN || hero_id == JUGGERNAUT)
    }
}

fn quoted_field<'a>(
    line: &'a str,
    prefix: &str,
    suffix: &str,
    line_number: usize,
) -> Result<&'a str, String> {
    let value = line
        .strip_prefix(prefix)
        .and_then(|value| value.strip_suffix(suffix))
        .ok_or_else(|| format!("line {line_number}: malformed quoted field: {line}"))?;
    if value.contains('"') || value.contains('\\') {
        return Err(format!(
            "line {line_number}: escaped quoted fields are unsupported"
        ));
    }
    Ok(value)
}

fn line_at<'a>(lines: &'a [&str], index: usize, what: &str) -> Result<&'a str, String> {
    lines
        .get(index)
        .copied()
        .ok_or_else(|| format!("unexpected end of JSON while reading {what}"))
}

fn extract_heroes(input: &str) -> Result<Vec<Hero>, String> {
    if input.contains('\r') {
        return Err("hero aliases JSON must use LF line endings".to_owned());
    }
    let lines = input.lines().collect::<Vec<_>>();
    let entries_open = lines
        .iter()
        .position(|line| *line == "  \"entries\": [")
        .ok_or_else(|| "hero aliases JSON has no pretty-printed entries array".to_owned())?;
    let mut index = entries_open + 1;
    let mut heroes = Vec::new();
    let mut seen_ids = BTreeSet::new();
    let mut previous_id: Option<String> = None;

    loop {
        let line = line_at(&lines, index, "entries array")?;
        if line == "  ]" {
            if heroes.is_empty() {
                return Err("entries array is empty".to_owned());
            }
            return Ok(heroes);
        }
        if line != "    {" {
            return Err(format!(
                "line {}: unrecognized line inside entries array: {line}",
                index + 1
            ));
        }
        index += 1;

        let hero_line = line_at(&lines, index, "hero_id")?;
        let hero_id =
            quoted_field(hero_line, "      \"hero_id\": \"", "\",", index + 1)?.to_owned();
        if !hero_id.starts_with("npc_dota_hero_") {
            return Err(format!("line {}: invalid hero id {hero_id:?}", index + 1));
        }
        if !seen_ids.insert(hero_id.clone()) {
            return Err(format!("line {}: duplicate hero id {hero_id}", index + 1));
        }
        if previous_id
            .as_ref()
            .is_some_and(|previous| previous >= &hero_id)
        {
            return Err(format!(
                "line {}: hero ids are not sorted: {hero_id}",
                index + 1
            ));
        }
        previous_id = Some(hero_id.clone());
        index += 1;

        let name_line = line_at(&lines, index, "display_name")?;
        let display_name =
            quoted_field(name_line, "      \"display_name\": \"", "\",", index + 1)?.to_owned();
        if display_name.trim() != display_name
            || display_name.is_empty()
            || display_name.chars().any(char::is_control)
        {
            return Err(format!(
                "line {}: invalid display name {display_name:?}",
                index + 1
            ));
        }
        index += 1;

        let aliases_line = line_at(&lines, index, "aliases array")?;
        let aliases = if aliases_line == "      \"aliases\": []" {
            index += 1;
            Vec::new()
        } else if aliases_line == "      \"aliases\": [" {
            index += 1;
            let mut aliases = Vec::new();
            loop {
                let line = line_at(&lines, index, "alias array")?;
                if line == "      ]" {
                    index += 1;
                    break aliases;
                }
                if line != "        {" {
                    return Err(format!(
                        "line {}: unrecognized line inside alias array: {line}",
                        index + 1
                    ));
                }
                index += 1;

                let text_line = line_at(&lines, index, "alias text")?;
                let text = quoted_field(text_line, "          \"text\": \"", "\",", index + 1)?;
                if text.is_empty() {
                    return Err(format!("line {}: alias text is empty", index + 1));
                }
                index += 1;

                let source_line = line_at(&lines, index, "alias source")?;
                let source =
                    quoted_field(source_line, "          \"source\": \"", "\",", index + 1)?;
                if !ALLOWED_SOURCES.contains(&source) {
                    return Err(format!(
                        "line {}: invalid alias source {source:?}",
                        index + 1
                    ));
                }
                index += 1;

                let reviewed_line = line_at(&lines, index, "reviewed field")?;
                if reviewed_line != "          \"reviewed\": false" {
                    return Err(format!(
                        "line {}: alias must end with reviewed: false",
                        index + 1
                    ));
                }
                index += 1;
                aliases.push(Alias {
                    text: text.to_owned(),
                    source: source.to_owned(),
                });

                match line_at(&lines, index, "alias object close")? {
                    "        }," => {
                        index += 1;
                        if line_at(&lines, index, "next alias")? != "        {" {
                            return Err(format!(
                                "line {}: trailing comma or unrecognized line in alias array",
                                index
                            ));
                        }
                    }
                    "        }" => {
                        index += 1;
                        if line_at(&lines, index, "alias array close")? != "      ]" {
                            return Err(format!(
                                "line {}: alias object is missing a comma or array close",
                                index
                            ));
                        }
                    }
                    other => {
                        return Err(format!(
                            "line {}: expected alias object close, got {other}",
                            index + 1
                        ));
                    }
                }
            }
        } else {
            return Err(format!(
                "line {}: aliases must be an array: {aliases_line}",
                index + 1
            ));
        };

        match line_at(&lines, index, "hero object close")? {
            "    }," => {
                index += 1;
                if line_at(&lines, index, "next hero")? != "    {" {
                    return Err(format!(
                        "line {}: trailing comma or unrecognized line inside entries array",
                        index
                    ));
                }
            }
            "    }" => {
                index += 1;
                if line_at(&lines, index, "entries array close")? != "  ]" {
                    return Err(format!(
                        "line {}: hero object is missing a comma or entries array close",
                        index
                    ));
                }
            }
            other => {
                return Err(format!(
                    "line {}: expected hero object close, got {other}",
                    index + 1
                ));
            }
        }
        heroes.push(Hero {
            hero_id,
            display_name,
            aliases,
        });
    }
}

fn data_aliases(heroes: &[Hero]) -> DataAliases {
    DataAliases(
        heroes
            .iter()
            .flat_map(|hero| {
                hero.aliases
                    .iter()
                    .map(|alias| (alias.text.clone(), hero.hero_id.clone()))
            })
            .collect(),
    )
}

fn inline_alias_fields(text: &str, source: &str) -> String {
    format!(
        "          \"text\": \"{text}\",\n          \"source\": \"{source}\",\n          \"reviewed\": false"
    )
}

fn inline_two_hero_document(first_id: &str, second_id: &str, first_alias_fields: &str) -> String {
    format!(
        r#"{{
  "schema": "kohbor.voice-hero-aliases/2",
  "entries": [
    {{
      "hero_id": "{first_id}",
      "display_name": "first hero",
      "aliases": [
        {{
{first_alias_fields}
        }}
      ]
    }},
    {{
      "hero_id": "{second_id}",
      "display_name": "second hero",
      "aliases": []
    }}
  ]
}}
"#
    )
}

fn cooldown_hero_ids() -> BTreeSet<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(COOLDOWN_TABLE_RELATIVE_PATH);
    let contents = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    let mut hero_ids = BTreeSet::new();

    for line in contents.lines() {
        let Some(value) = line.trim().strip_prefix("\"hero_id\": \"") else {
            continue;
        };
        let hero_id = value
            .strip_suffix("\",")
            .unwrap_or_else(|| panic!("malformed hero_id in {}: {line}", path.display()));
        if hero_id.starts_with("npc_dota_hero_") {
            assert!(
                hero_ids.insert(hero_id.to_owned()),
                "duplicate cooldown hero id {hero_id}"
            );
        }
    }
    hero_ids
}

fn timer_context<'a>(
    aliases: &'a DataAliases,
    role_tags: &'a TestRoleTags,
    known_enemies: &'a [HeroId],
) -> IntentContext<'a> {
    IntentContext {
        aliases,
        role_tags,
        known_enemies,
    }
}

fn item_timer(hero_id: &str, via: TargetVia) -> Outcome {
    Outcome::Intent(Intent::StartEnemyItemTimer {
        item: TimerItem::Bkb,
        hero_id: hero_id.to_owned(),
        via,
        source: ReportSource::UserReported,
    })
}

fn ult_timer(hero_id: &str) -> Outcome {
    Outcome::Intent(Intent::StartEnemyUltTimer {
        hero_id: hero_id.to_owned(),
        via: TargetVia::Name,
        source: ReportSource::UserReported,
    })
}

#[test]
fn generated_data_has_the_expected_shape_and_header() {
    assert!(
        HERO_ALIASES_JSON.contains("\"build\": 7024"),
        "hero aliases header is missing build 7024"
    );
    assert!(
        HERO_ALIASES_JSON.contains("kohbor.voice-hero-aliases/2"),
        "hero aliases header has an unexpected or missing schema"
    );
    assert!(
        HERO_ALIASES_JSON.contains("UNVERIFIED"),
        "hero aliases provenance must mark display names UNVERIFIED"
    );
    for marker in ["localization", "dota_thai", "dota_english", "game_loc"] {
        assert!(
            !HERO_ALIASES_JSON.to_lowercase().contains(marker),
            "hero aliases data must not name the game localization ({marker})"
        );
    }
    assert!(
        HERO_ALIASES_JSON.contains("thai_aliases.json"),
        "hero aliases provenance must name the team-written list"
    );

    assert!(
        HERO_ALIASES_JSON.ends_with('\n'),
        "hero aliases JSON must end with LF"
    );
    let heroes = extract_heroes(HERO_ALIASES_JSON).expect("strict hero alias extraction failed");
    assert_eq!(heroes.len(), 130, "expected exactly 130 hero entries");

    let hero_ids = heroes
        .iter()
        .map(|hero| hero.hero_id.clone())
        .collect::<BTreeSet<_>>();
    let cooldown_ids = cooldown_hero_ids();
    assert_eq!(cooldown_ids.len(), 130, "expected 130 cooldown hero ids");
    assert_eq!(
        hero_ids, cooldown_ids,
        "hero alias ids must exactly match the cooldown table hero ids"
    );

    for hero in &heroes {
        assert!(
            hero.hero_id.starts_with("npc_dota_hero_"),
            "hero id {} must start with npc_dota_hero_",
            hero.hero_id
        );
        if hero.hero_id == BASE || hero.hero_id == TARGET_DUMMY {
            assert!(
                hero.aliases.is_empty(),
                "non-playable hero {} must have an intentionally empty alias list",
                hero.hero_id
            );
        } else {
            assert!(
                !hero.aliases.is_empty(),
                "playable hero {} must have at least one alias",
                hero.hero_id
            );
        }
        for alias in &hero.aliases {
            assert!(
                !alias.text.is_empty(),
                "hero {} has an empty alias",
                hero.hero_id
            );
            assert!(
                ALLOWED_SOURCES.contains(&alias.source.as_str()),
                "hero {} has invalid alias source {:?}",
                hero.hero_id,
                alias.source
            );
        }
    }
}

#[test]
fn no_alias_comes_from_the_game_localization_and_team_aliases_cover_most_heroes() {
    let heroes = extract_heroes(HERO_ALIASES_JSON).expect("strict hero alias extraction failed");
    let mut with_thai = 0_usize;
    for hero in &heroes {
        for alias in &hero.aliases {
            assert!(
                !alias.source.starts_with("game_loc"),
                "hero {} alias {:?} has a localization source",
                hero.hero_id,
                alias.text
            );
        }
        if hero.aliases.iter().any(|alias| {
            alias.source == "team"
                && alias
                    .text
                    .chars()
                    .any(|ch| ('\u{0e01}'..='\u{0e4e}').contains(&ch))
        }) {
            with_thai += 1;
        }
        if hero.hero_id != BASE && hero.hero_id != TARGET_DUMMY {
            assert!(
                hero.aliases.iter().any(|alias| alias.source == "spoken_en"),
                "playable hero {} must keep its English display name",
                hero.hero_id
            );
        }
    }
    assert_eq!(with_thai, 125, "heroes with a team-written Thai alias");
}

#[test]
fn every_entry_has_a_spoken_display_name_and_the_extractor_requires_one() {
    let heroes = extract_heroes(HERO_ALIASES_JSON).expect("strict hero alias extraction failed");
    for hero in &heroes {
        assert!(!hero.display_name.is_empty(), "{}", hero.hero_id);
        assert!(
            !hero.display_name.contains('_'),
            "{}: {}",
            hero.hero_id,
            hero.display_name
        );
    }
    let valid = inline_two_hero_document(
        "npc_dota_hero_abaddon",
        "npc_dota_hero_zuus",
        &inline_alias_fields("alias", "team"),
    );
    let parsed = extract_heroes(&valid).expect("valid document");
    assert_eq!(parsed[0].display_name, "first hero");
    assert!(
        extract_heroes(&valid.replace("      \"display_name\": \"first hero\",\n", "")).is_err()
    );
    assert!(extract_heroes(&valid.replace("first hero", " first hero")).is_err());
}

#[test]
fn strict_extractor_rejects_unrecognized_lines_inside_entries() {
    let valid = inline_two_hero_document(
        "npc_dota_hero_abaddon",
        "npc_dota_hero_zuus",
        &inline_alias_fields("alias", "team"),
    );
    let broken = valid.replace(
        "  \"entries\": [\n",
        "  \"entries\": [\n    \"unexpected\",\n",
    );

    assert!(extract_heroes(&broken).is_err());
}

#[test]
fn strict_extractor_rejects_aliases_missing_a_required_key() {
    let broken = inline_two_hero_document(
        "npc_dota_hero_abaddon",
        "npc_dota_hero_zuus",
        "          \"text\": \"alias\",\n          \"reviewed\": false",
    );

    assert!(extract_heroes(&broken).is_err());
}

#[test]
fn strict_extractor_rejects_alias_keys_out_of_order() {
    let broken = inline_two_hero_document(
        "npc_dota_hero_abaddon",
        "npc_dota_hero_zuus",
        "          \"source\": \"team\",\n          \"text\": \"alias\",\n          \"reviewed\": false",
    );

    assert!(extract_heroes(&broken).is_err());
}

#[test]
fn strict_extractor_rejects_extra_alias_keys() {
    let fields = format!(
        "{}\n          \"extra\": \"unexpected\"",
        inline_alias_fields("alias", "team").replace("\"reviewed\": false", "\"reviewed\": false,")
    );
    let broken = inline_two_hero_document("npc_dota_hero_abaddon", "npc_dota_hero_zuus", &fields);

    assert!(extract_heroes(&broken).is_err());
}

#[test]
fn strict_extractor_rejects_duplicate_hero_ids() {
    let broken = inline_two_hero_document(
        "npc_dota_hero_abaddon",
        "npc_dota_hero_abaddon",
        &inline_alias_fields("alias", "team"),
    );

    assert!(extract_heroes(&broken).is_err());
}

#[test]
fn strict_extractor_rejects_unsorted_hero_ids() {
    let broken = inline_two_hero_document(
        "npc_dota_hero_zuus",
        "npc_dota_hero_abaddon",
        &inline_alias_fields("alias", "team"),
    );

    assert!(extract_heroes(&broken).is_err());
}

#[test]
fn strict_extractor_rejects_unknown_alias_sources() {
    let broken = inline_two_hero_document(
        "npc_dota_hero_abaddon",
        "npc_dota_hero_zuus",
        &inline_alias_fields("alias", "game_loc_unknown"),
    );

    assert!(extract_heroes(&broken).is_err());
}

#[test]
fn strict_extractor_rejects_aliases_with_backslashes() {
    let broken = inline_two_hero_document(
        "npc_dota_hero_abaddon",
        "npc_dota_hero_zuus",
        &inline_alias_fields(r"alias\\with-slash", "hand"),
    );

    assert!(extract_heroes(&broken).is_err());
}

#[test]
fn strict_extractor_rejects_aliases_with_quotes() {
    let broken = inline_two_hero_document(
        "npc_dota_hero_abaddon",
        "npc_dota_hero_zuus",
        &inline_alias_fields(r#"say \"quote\""#, "hand"),
    );

    assert!(extract_heroes(&broken).is_err());
}

#[test]
fn strict_extractor_rejects_reviewed_aliases() {
    let fields = inline_alias_fields("alias", "team").replace("false", "true");
    let broken = inline_two_hero_document("npc_dota_hero_abaddon", "npc_dota_hero_zuus", &fields);

    assert!(extract_heroes(&broken).is_err());
}

#[test]
fn every_generated_alias_is_already_normalized_by_s1() {
    let heroes = extract_heroes(HERO_ALIASES_JSON).expect("strict hero alias extraction failed");
    let offenders = heroes
        .iter()
        .flat_map(|hero| {
            hero.aliases.iter().filter_map(|alias| {
                let normalized = normalize(&alias.text);
                (normalized.as_str() != alias.text.as_str()).then(|| {
                    format!(
                        "hero {} alias {:?} normalizes to {normalized:?}",
                        hero.hero_id, alias.text
                    )
                })
            })
        })
        .collect::<Vec<_>>();
    assert!(
        offenders.is_empty(),
        "generated aliases that differ from S1 normalize: {offenders:#?}"
    );
}

#[test]
fn collisions_are_preserved_and_aliases_are_unique_per_hero() {
    let heroes = extract_heroes(HERO_ALIASES_JSON).expect("strict hero alias extraction failed");
    let mut alias_owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for hero in &heroes {
        let mut seen_aliases = BTreeSet::new();
        for alias in &hero.aliases {
            assert!(
                seen_aliases.insert(alias.text.as_str()),
                "hero {} repeats alias {:?}",
                hero.hero_id,
                alias.text
            );
            alias_owners
                .entry(normalize(&alias.text))
                .or_default()
                .insert(hero.hero_id.clone());
        }
    }

    let actual = alias_owners
        .into_iter()
        .filter(|(_, owners)| owners.len() > 1)
        .map(|(alias, owners)| (alias, owners.into_iter().collect::<Vec<_>>()))
        .collect::<Vec<_>>();
    let expected = vec![
        (
            "es".to_owned(),
            vec![EARTH_SPIRIT.to_owned(), EARTHSHAKER.to_owned()],
        ),
        (
            "ss".to_owned(),
            vec![
                "npc_dota_hero_shadow_shaman".to_owned(),
                STORM_SPIRIT.to_owned(),
            ],
        ),
        (
            "void".to_owned(),
            vec![
                "npc_dota_hero_faceless_void".to_owned(),
                "npc_dota_hero_void_spirit".to_owned(),
            ],
        ),
    ];
    assert_eq!(actual, expected, "normalized alias collision set changed");
}

#[test]
fn real_alias_data_resolves_s1_intents_and_ambiguity() {
    let heroes = extract_heroes(HERO_ALIASES_JSON).expect("strict hero alias extraction failed");
    let aliases = data_aliases(&heroes);
    let role_tags = TestRoleTags;
    let known_enemies = [
        STORM_SPIRIT.to_owned(),
        PHANTOM_ASSASSIN.to_owned(),
        SNIPER.to_owned(),
    ];
    let context = timer_context(&aliases, &role_tags, &known_enemies);

    for transcript in ["Storm Spirit ฝั่งนู้น อัลติแล้ว", "สตอร์มสปิริต ฝั่งนู้น อัลติแล้ว"]
    {
        assert_eq!(
            parse_intent(transcript, &context),
            ult_timer(STORM_SPIRIT),
            "unexpected S1 outcome for transcript {transcript:?}"
        );
    }
    assert_eq!(
        parse_intent("PA ฝั่งนู้น BKB แล้ว", &context),
        item_timer(PHANTOM_ASSASSIN, TargetVia::Name),
        "PA alias should resolve to the known Phantom Assassin"
    );
    assert_eq!(
        parse_intent("carry ฝั่งนู้น BKB แล้ว", &context),
        item_timer(PHANTOM_ASSASSIN, TargetVia::RoleCarry),
        "carry role should resolve to the only known carry"
    );

    let es_owners = aliases
        .0
        .iter()
        .filter(|(alias, _)| normalize(alias) == "es")
        .map(|(_, hero_id)| hero_id.clone())
        .collect::<BTreeSet<_>>();
    let expected_es_owners = [EARTHSHAKER, EARTH_SPIRIT]
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    assert_eq!(
        es_owners, expected_es_owners,
        "the data must map normalized alias `es` to Earthshaker and Earth Spirit"
    );

    assert_eq!(
        parse_intent("es ฝั่งนู้น อัลติแล้ว", &context),
        Outcome::AskBack {
            reason: AskBackReason::AmbiguousHero,
            candidates: expected_es_owners.into_iter().collect(),
            command: PendingCommand::UltTimer,
        },
        "ambiguous es alias should ask back with the sorted data-derived hero ids"
    );
}

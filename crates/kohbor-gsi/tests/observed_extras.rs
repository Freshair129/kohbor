//! Every field in a real in-progress payload (capture 2026-12-01, identifiers redacted by the
//! capture tool) is either read by `admission`, read by `observed`, on a short list of fields that
//! are deliberately never read, or on the list of captured fields that no code reads yet (a gap).

use kohbor_gsi::admission::Field;
use kohbor_gsi::observed::{parse_observed_extras, WinTeam};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn fixture() -> Value {
    serde_json::from_str(include_str!("captured/in-progress-full.json")).unwrap()
}

fn fifteen_block_fixture() -> Value {
    serde_json::from_str(include_str!("captured/in-progress-fifteen.json")).unwrap()
}

fn leaves(value: &Value, prefix: &str, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(object) if !object.is_empty() => {
            for (key, child) in object {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                leaves(child, &path, out);
            }
        }
        Value::Array(array) if !array.is_empty() => {
            for (index, child) in array.iter().enumerate() {
                let path = if prefix.is_empty() {
                    index.to_string()
                } else {
                    format!("{prefix}.{index}")
                };
                leaves(child, &path, out);
            }
        }
        _ => {
            out.insert(normalize(prefix));
        }
    }
}

/// Numbered GSI keys become stable `N` paths; modifier names become `<modifier>`.
fn normalize(path: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (index, part) in path.split('.').enumerate() {
        let trimmed = part.trim_end_matches(|c: char| c.is_ascii_digit());
        let is_numbered = trimmed != part
            && matches!(
                trimmed,
                "ability"
                    | "o"
                    | "slot"
                    | "stash"
                    | "teleport"
                    | "neutral"
                    | "preserved_neutral"
                    | "talent_"
                    | "victimid_"
                    | "wearable"
            );
        let event_index = part.parse::<usize>().is_ok()
            && index > 0
            && path.split('.').nth(index - 1) == Some("events");
        parts.push(if is_numbered {
            format!("{trimmed}N")
        } else if event_index {
            "N".to_owned()
        } else {
            part.to_owned()
        });
    }
    let joined = parts.join(".");
    if let Some(rest) = joined.strip_prefix("hero.permanent_buffs.") {
        if let Some(field) = rest.rsplit_once('.').map(|(_, field)| field) {
            return format!("hero.permanent_buffs.<modifier>.{field}");
        }
    }
    joined
}

const ADMISSION: &[&str] = &[
    "provider.appid",
    "player.activity",
    "player.steamid",
    "player.team_name",
    "player.kills",
    "player.kill_streak",
    "player.deaths",
    "player.assists",
    "player.last_hits",
    "player.denies",
    "player.gpm",
    "player.xpm",
    "player.gold",
    "map.customgamename",
    "map.game_state",
    "map.matchid",
    "map.radiant_score",
    "map.dire_score",
    "map.clock_time",
    "map.daytime",
    "map.nightstalker_night",
    "hero.name",
    "hero.level",
    "hero.health",
    "hero.max_health",
    "hero.mana_percent",
    "hero.alive",
    "hero.respawn_seconds",
    "abilities.abilityN.name",
    "abilities.abilityN.level",
    "abilities.abilityN.cooldown",
    "abilities.abilityN.ultimate",
    "abilities.abilityN.can_cast",
    "abilities.abilityN.passive",
    "abilities.abilityN.ability_active",
    "items.slotN.name",
    "items.slotN.cooldown",
    "items.slotN.charges",
    "items.slotN.item_charges",
    "items.slotN.can_cast",
    "items.slotN.passive",
    "items.teleportN.name",
    "items.teleportN.cooldown",
    "items.teleportN.charges",
    "items.teleportN.item_charges",
    "items.teleportN.can_cast",
    "items.teleportN.passive",
    "items.neutralN.name",
    "items.neutralN.passive",
];

const OBSERVED: &[&str] = &[
    "hero.permanent_buffs",
    "provider.name",
    "provider.version",
    "provider.timestamp",
    "hero.id",
    "hero.xp",
    "hero.xpos",
    "hero.ypos",
    "hero.mana",
    "hero.max_mana",
    "hero.health_percent",
    "hero.buyback_cost",
    "hero.buyback_cooldown",
    "hero.attributes_level",
    "hero.facet",
    "hero.aghanims_scepter",
    "hero.aghanims_shard",
    "hero.break",
    "hero.disarmed",
    "hero.has_debuff",
    "hero.hexed",
    "hero.magicimmune",
    "hero.muted",
    "hero.silenced",
    "hero.smoked",
    "hero.stunned",
    "hero.talent_N",
    "hero.permanent_buffs.<modifier>.stack_count",
    "player.player_slot",
    "player.team_slot",
    "player.commands_issued",
    "player.gold_reliable",
    "player.gold_unreliable",
    "player.gold_from_creep_kills",
    "player.gold_from_hero_kills",
    "player.gold_from_income",
    "player.gold_from_shared",
    "player.gold_from_summon_kills",
    "player.kill_list.victimid_N",
    "map.game_time",
    "map.name",
    "map.paused",
    "map.win_team",
    "map.ward_purchase_cooldown",
    "abilities.abilityN.max_cooldown",
    "abilities.abilityN.charges",
    "abilities.abilityN.max_charges",
    "abilities.abilityN.charge_cooldown",
    "items.slotN.item_level",
    "items.slotN.purchaser",
    "items.slotN.max_cooldown",
    // Only compared with "empty" (the `empty` flag); the stash item's name itself is not kept.
    "items.stashN.name",
    "items.stashN.item_level",
    "items.stashN.purchaser",
    "items.teleportN.item_level",
    "items.teleportN.purchaser",
    "items.teleportN.max_cooldown",
    "items.neutralN.item_level",
    "items.neutralN.purchaser",
    "items.preserved_neutralN.name",
    "minimap.oN.team",
    "minimap.oN.unitname",
    "minimap.oN.xpos",
    "minimap.oN.ypos",
];

/// Never read: the credential, player identifiers, match identifiers, chat text, cosmetics and the
/// `minimap` object fields outside the four last-seen fields (UI-027: name, image, yaw, visionrange).
const NEVER_READ: &[&str] = &[
    "auth.token",
    "events.N.message",
    "league.match_id",
    "player.accountid",
    "player.name",
    "wearables.wearableN",
    "minimap.oN.image",
    "minimap.oN.name",
    "minimap.oN.visionrange",
    "minimap.oN.yaw",
];

/// Captured but not read by any code today. A gap, not a decision: nothing in `admission` or
/// `observed` reads these stash fields (`admission` reads only slot0-8, teleport0 and neutral0;
/// `observed` reads item_level, purchaser, max_cooldown and the "empty" name of every item).
const NOT_READ_YET: &[&str] = &[
    // Diff blocks and the newly requested registered blocks are payload paths, not app reads.
    "added.minimap.oN",
    "added.minimap.oN.name",
    "buildings.radiant.dota_goodguys_fort.health",
    "buildings.radiant.dota_goodguys_fort.max_health",
    "buildings.radiant.dota_goodguys_tower1_bot.health",
    "buildings.radiant.dota_goodguys_tower1_bot.max_health",
    "buildings.radiant.dota_goodguys_tower1_mid.health",
    "buildings.radiant.dota_goodguys_tower1_mid.max_health",
    "buildings.radiant.dota_goodguys_tower1_top.health",
    "buildings.radiant.dota_goodguys_tower1_top.max_health",
    "buildings.radiant.dota_goodguys_tower2_bot.health",
    "buildings.radiant.dota_goodguys_tower2_bot.max_health",
    "buildings.radiant.dota_goodguys_tower2_mid.health",
    "buildings.radiant.dota_goodguys_tower2_mid.max_health",
    "buildings.radiant.dota_goodguys_tower2_top.health",
    "buildings.radiant.dota_goodguys_tower2_top.max_health",
    "buildings.radiant.dota_goodguys_tower3_bot.health",
    "buildings.radiant.dota_goodguys_tower3_bot.max_health",
    "buildings.radiant.dota_goodguys_tower3_mid.health",
    "buildings.radiant.dota_goodguys_tower3_mid.max_health",
    "buildings.radiant.dota_goodguys_tower3_top.health",
    "buildings.radiant.dota_goodguys_tower3_top.max_health",
    "buildings.radiant.dota_goodguys_tower4_bot.health",
    "buildings.radiant.dota_goodguys_tower4_bot.max_health",
    "buildings.radiant.dota_goodguys_tower4_top.health",
    "buildings.radiant.dota_goodguys_tower4_top.max_health",
    "buildings.radiant.good_rax_melee_bot.health",
    "buildings.radiant.good_rax_melee_bot.max_health",
    "buildings.radiant.good_rax_melee_mid.health",
    "buildings.radiant.good_rax_melee_mid.max_health",
    "buildings.radiant.good_rax_melee_top.health",
    "buildings.radiant.good_rax_melee_top.max_health",
    "buildings.radiant.good_rax_range_bot.health",
    "buildings.radiant.good_rax_range_bot.max_health",
    "buildings.radiant.good_rax_range_mid.health",
    "buildings.radiant.good_rax_range_mid.max_health",
    "buildings.radiant.good_rax_range_top.health",
    "buildings.radiant.good_rax_range_top.max_health",
    "couriers",
    "draft",
    "events.N.channel_type",
    "events.N.data",
    "events.N.event_type",
    "events.N.game_time",
    "events.N.player_id",
    // Captured stash paths that admission and observed do not read.
    "items.stashN.can_cast",
    "items.stashN.charges",
    "items.stashN.cooldown",
    "items.stashN.item_charges",
    "items.stashN.passive",
    "league.league_id",
    "league.selection_priority.current_priority_team_id",
    "league.selection_priority.non_priority_team_choice",
    "league.selection_priority.previous_priority_team_id",
    "league.selection_priority.priority_team_choice",
    "league.selection_priority.rules",
    "league.selection_priority.used_coin_toss",
    "neutralitems",
    "previously.hero.alive",
    "previously.hero.disarmed",
    "previously.hero.health",
    "previously.hero.health_percent",
    "previously.hero.mana",
    "previously.hero.mana_percent",
    "previously.hero.xpos",
    "previously.hero.ypos",
    "previously.minimap.oN.image",
    "previously.minimap.oN.name",
    "previously.minimap.oN.team",
    "previously.minimap.oN.unitname",
    "previously.minimap.oN.visionrange",
    "previously.minimap.oN.xpos",
    "previously.minimap.oN.yaw",
    "previously.minimap.oN.ypos",
    "roshan",
];

/// Normalized paths of the 2026-12-01 six-block capture (`docs/data/gsi-captured-paths.json`).
fn captured_paths() -> BTreeSet<String> {
    let rows: Value =
        serde_json::from_str(include_str!("../../../docs/data/gsi-captured-paths.json")).unwrap();
    rows.as_array()
        .unwrap()
        .iter()
        .filter_map(|row| row["path"].as_str())
        .filter(|path| !path.ends_with("{}"))
        .map(normalize)
        .collect()
}

#[test]
fn every_field_in_the_real_payload_is_read_or_deliberately_never_read() {
    let known: BTreeSet<String> = ADMISSION
        .iter()
        .chain(OBSERVED)
        .chain(NEVER_READ)
        .chain(NOT_READ_YET)
        .map(|path| (*path).to_owned())
        .collect();
    for (label, body) in [
        ("six-block", fixture()),
        ("fifteen-block", fifteen_block_fixture()),
    ] {
        let mut seen = BTreeSet::new();
        leaves(&body, "", &mut seen);
        assert!(seen.len() > 100, "{label} fixture should be a full payload");
        let unaccounted: Vec<_> = seen.difference(&known).collect();
        assert!(
            unaccounted.is_empty(),
            "{label} fields nobody reads: {unaccounted:?}"
        );
    }
}

#[test]
fn every_not_read_yet_path_occurs_in_the_fixture_or_the_capture_and_in_no_other_list() {
    let captured = captured_paths();
    let mut fixtures = BTreeSet::new();
    for body in [fixture(), fifteen_block_fixture()] {
        let mut seen = BTreeSet::new();
        leaves(&body, "", &mut seen);
        fixtures.extend(seen);
    }
    for path in NOT_READ_YET {
        assert!(
            fixtures.contains(*path) || captured.contains(*path),
            "{path} is on NOT_READ_YET but occurs in neither fixture nor capture list"
        );
    }
    for path in NOT_READ_YET {
        assert!(
            !ADMISSION.contains(path) && !OBSERVED.contains(path) && !NEVER_READ.contains(path),
            "{path} is on NOT_READ_YET and on another list"
        );
    }
}

#[test]
fn parses_the_real_payload_into_typed_values() {
    let extras = parse_observed_extras(&fixture());
    assert_eq!(extras.provider.name, Field::Value("Dota 2".into()));
    assert_eq!(extras.provider.version, Field::Value(48));
    assert_eq!(extras.provider.timestamp, Field::Value(1_796_077_184));

    let hero = &extras.hero;
    assert_eq!(hero.id, Field::Value(14));
    assert_eq!(hero.xp, Field::Value(16_469));
    assert_eq!(
        (hero.xpos.clone(), hero.ypos.clone()),
        (Field::Value(-288), Field::Value(480))
    );
    assert_eq!(
        (hero.mana.clone(), hero.max_mana.clone()),
        (Field::Value(874), Field::Value(874))
    );
    assert_eq!(hero.health_percent, Field::Value(100));
    assert_eq!(hero.buyback_cost, Field::Value(875));
    assert_eq!(hero.buyback_cooldown, Field::Value(0));
    assert_eq!(hero.attributes_level, Field::Value(2));
    assert_eq!(hero.facet, Field::Value(0));
    for flag in [
        &hero.aghanims_scepter,
        &hero.aghanims_shard,
        &hero.breaked,
        &hero.disarmed,
        &hero.has_debuff,
        &hero.hexed,
        &hero.magic_immune,
        &hero.muted,
        &hero.silenced,
        &hero.smoked,
        &hero.stunned,
    ] {
        assert_eq!(*flag, Field::Value(false));
    }
    let talents: Vec<_> = hero.talents.iter().map(|t| t.value().copied()).collect();
    assert_eq!(
        talents,
        [false, true, true, false, false, false, false, false].map(Some)
    );
    let Field::Value(buffs) = &hero.permanent_buffs else {
        panic!("permanent buffs should be read")
    };
    let buffs: Vec<_> = buffs
        .iter()
        .map(|b| (b.modifier.as_str(), b.stack_count))
        .collect();
    assert_eq!(
        buffs,
        [
            ("modifier_item_foragers_nuts_consumed", 3),
            ("modifier_pudge_innate_graft_flesh", 12)
        ]
    );

    let player = &extras.player;
    assert_eq!(player.player_slot, Field::Value(3));
    assert_eq!(player.team_slot, Field::Value(1));
    assert_eq!(player.commands_issued, Field::Value(3_568));
    assert_eq!(player.gold_reliable, Field::Value(688));
    assert_eq!(player.gold_unreliable, Field::Value(270));
    assert_eq!(player.gold_from_creep_kills, Field::Value(2_275));
    assert_eq!(player.gold_from_hero_kills, Field::Value(3_305));
    assert_eq!(player.gold_from_income, Field::Value(2_560));
    assert_eq!(player.gold_from_shared, Field::Value(1_615));
    assert_eq!(player.gold_from_summon_kills, Field::Value(0));
    let Field::Value(kills) = &player.kill_list else {
        panic!("kill list should be read")
    };
    let kills: Vec<_> = kills.iter().map(|k| (k.victim_id, k.count)).collect();
    assert_eq!(kills, [(0, 3), (1, 4), (4, 2)]);

    let map = &extras.map;
    assert_eq!(map.game_time, Field::Value(2_054));
    assert_eq!(map.name, Field::Value("start".into()));
    assert_eq!(map.paused, Field::Value(false));
    assert_eq!(map.win_team, Field::Value(WinTeam::None));
    assert_eq!(map.ward_purchase_cooldown, Field::Value(45));

    let Field::Value(abilities) = &extras.abilities else {
        panic!("abilities should be read")
    };
    assert_eq!(abilities.len(), 8);
    assert_eq!(abilities[0].max_cooldown, Field::Value(13));
    assert_eq!(
        abilities[0].charges,
        Field::Missing,
        "a hook has no charges"
    );
    assert_eq!(abilities[5].charges, Field::Value(45));
    assert_eq!(abilities[5].max_charges, Field::Value(45));
    assert_eq!(abilities[5].charge_cooldown, Field::Value(0));

    let Field::Value(items) = &extras.items else {
        panic!("items should be read")
    };
    let find = |key: &str| items.iter().find(|item| item.key == key).unwrap();
    assert_eq!(
        items.len(),
        23,
        "slots, stash, teleport, neutral and preserved neutral"
    );
    assert_eq!(find("slot2").max_cooldown, Field::Value(31));
    assert_eq!(find("slot2").purchaser, Field::Value(6));
    assert_eq!(find("neutral1").item_level, Field::Value(2));
    assert!(find("preserved_neutral7").empty);
    assert!(!find("stash0").empty);
    assert_eq!(find("teleport0").max_cooldown, Field::Value(81));
}

#[test]
fn wrong_types_and_out_of_range_values_are_invalid_never_zero() {
    let extras = parse_observed_extras(&json!({
        "hero": {"xp": "9", "mana": -5, "stunned": 1, "facet": 99,
                 "permanent_buffs": {"Bad Name": {"stack_count": 1}}},
        "player": {"commands_issued": 1.5, "kill_list": {"victimid_x": 1}},
        "map": {"win_team": "purple", "paused": "no", "game_time": 9_999_999},
        "abilities": [],
        "items": "none"
    }));
    assert_eq!(extras.hero.xp, Field::Invalid);
    assert_eq!(extras.hero.mana, Field::Invalid);
    assert_eq!(extras.hero.stunned, Field::Invalid);
    assert_eq!(extras.hero.facet, Field::Invalid);
    assert_eq!(extras.hero.permanent_buffs, Field::Invalid);
    assert_eq!(extras.player.commands_issued, Field::Invalid);
    assert_eq!(extras.player.kill_list, Field::Invalid);
    assert_eq!(extras.map.win_team, Field::Invalid);
    assert_eq!(extras.map.paused, Field::Invalid);
    assert_eq!(extras.map.game_time, Field::Invalid);
    assert_eq!(extras.abilities, Field::Invalid);
    assert_eq!(extras.items, Field::Invalid);
}

#[test]
fn an_empty_or_menu_payload_leaves_everything_unknown() {
    let extras = parse_observed_extras(&json!({"provider": {"appid": 570}, "player": {}}));
    assert_eq!(extras.hero.id, Field::Missing);
    assert_eq!(extras.hero.permanent_buffs, Field::Missing);
    assert_eq!(extras.player.kill_list, Field::Missing);
    assert_eq!(extras.map.win_team, Field::Missing);
    assert_eq!(extras.abilities, Field::Missing);
    assert_eq!(extras.items, Field::Missing);
    assert!(extras.hero.talents.iter().all(|t| *t == Field::Missing));
}

#[test]
fn the_player_identifiers_are_not_part_of_the_parsed_model() {
    let text = format!("{:?}", parse_observed_extras(&fixture()));
    assert!(!text.contains("<redacted>"));
    assert!(!text.contains("accountid"));
}

mod snapshot_contract {
    use super::*;
    use kohbor_gsi::admission::OwnLoadout;
    use kohbor_gsi::{
        admit, build_snapshot_with_observed, steamid64_from_account_id, Outcome, SourceState,
    };

    const TOKEN: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNO-_";

    fn source() -> SourceState {
        SourceState {
            generation: 2,
            sequence: Some(15),
            age_ms: Some(100),
            session_epoch: Some(3),
            identity_revision: 1,
        }
    }

    fn live_body() -> (Value, u64) {
        let owner = steamid64_from_account_id(12_345);
        let mut body = fixture();
        body["auth"] = json!({"token": TOKEN});
        body["player"]["steamid"] = json!(owner.to_string());
        body["map"]["matchid"] = json!("8000000001");
        (body, owner)
    }

    fn validator() -> jsonschema::Validator {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../contracts/own-snapshot.schema.json"
        );
        let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        jsonschema::validator_for(&schema).unwrap()
    }

    #[test]
    fn a_real_payload_builds_a_2_3_0_snapshot_that_satisfies_the_schema() {
        let (body, owner) = live_body();
        let outcome = admit(&body, TOKEN, Some(owner), None);
        assert!(matches!(outcome, Outcome::Admitted(_)));
        let extras = parse_observed_extras(&body);
        let snapshot =
            build_snapshot_with_observed(&outcome, &OwnLoadout::unknown(), Some(&extras), source());
        let errors: Vec<String> = validator()
            .iter_errors(&snapshot)
            .map(|error| error.to_string())
            .collect();
        assert!(errors.is_empty(), "{errors:?}\n{snapshot:#}");
        assert_eq!(snapshot["schema_version"], "2.3.0");
        assert_eq!(snapshot["observed"]["hero"]["xp"]["value"], 16_469);
        assert_eq!(snapshot["observed"]["hero"]["xp"]["availability"], "fresh");
        assert_eq!(snapshot["observed"]["hero"]["talents"][1]["value"], true);
        assert_eq!(snapshot["observed"]["map"]["win_team"]["value"], "none");
        assert_eq!(
            snapshot["observed"]["player"]["kill_list"]["value"][1],
            json!({"victim_id": 1, "count": 4})
        );
        let text = snapshot.to_string();
        assert!(!text.contains("accountid") && !text.contains("<redacted>"));
    }

    #[test]
    fn without_observed_extras_the_block_is_null_and_still_valid() {
        let (body, owner) = live_body();
        let outcome = admit(&body, TOKEN, Some(owner), None);
        let snapshot =
            build_snapshot_with_observed(&outcome, &OwnLoadout::unknown(), None, source());
        assert!(snapshot["observed"].is_null());
        assert!(validator().is_valid(&snapshot));
    }

    #[test]
    fn a_stale_snapshot_marks_observed_values_stale_not_fresh() {
        let (body, owner) = live_body();
        let outcome = admit(&body, TOKEN, Some(owner), None);
        let extras = parse_observed_extras(&body);
        let mut state = source();
        state.age_ms = Some(2_001);
        let snapshot =
            build_snapshot_with_observed(&outcome, &OwnLoadout::unknown(), Some(&extras), state);
        assert_eq!(snapshot["observed"]["hero"]["xp"]["availability"], "stale");
        assert!(validator().is_valid(&snapshot));
    }

    #[test]
    fn an_unverified_owner_never_exposes_observed_values() {
        let (body, _) = live_body();
        let other = steamid64_from_account_id(99);
        let outcome = admit(&body, TOKEN, Some(other), None);
        let extras = parse_observed_extras(&body);
        let snapshot =
            build_snapshot_with_observed(&outcome, &OwnLoadout::unknown(), Some(&extras), source());
        assert!(snapshot["observed"].is_null());
    }
}

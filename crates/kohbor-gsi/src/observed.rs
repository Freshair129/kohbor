//! Typed, bounded read of every GSI field seen in the 2026-12-01 capture that the admission
//! stage does not already carry.
//!
//! These values are local-only read-model input. They never reach the cloud projection, and
//! nothing here changes `Admitted`, `OwnLoadout` or the own-snapshot contract. Identifiers of
//! the player (`player.name`, `player.accountid`) are deliberately NOT read: nothing needs them,
//! and `player.steamid` is already used once, for ownership, in `admission`.
//!
//! Every field is `Missing` (absent), `Invalid` (wrong type or out of range) or a value. Unknown is
//! a real state; nothing is defaulted to zero.

use crate::admission::Field;
use serde_json::Value;

const MAX_BUFFS: usize = 32;
const MAX_KILL_LIST: usize = 16;
const MAX_ABILITIES: usize = 8;
const MAX_ITEMS: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub struct ProviderExtras {
    pub name: Field<String>,
    pub version: Field<i64>,
    pub timestamp: Field<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeroExtras {
    /// Numeric hero id (`hero.id`); the string name is carried by `admission`.
    pub id: Field<i64>,
    pub xp: Field<i64>,
    pub xpos: Field<i64>,
    pub ypos: Field<i64>,
    pub mana: Field<i64>,
    pub max_mana: Field<i64>,
    pub health_percent: Field<i64>,
    pub buyback_cost: Field<i64>,
    pub buyback_cooldown: Field<i64>,
    pub attributes_level: Field<i64>,
    pub facet: Field<i64>,
    pub aghanims_scepter: Field<bool>,
    pub aghanims_shard: Field<bool>,
    pub breaked: Field<bool>,
    pub disarmed: Field<bool>,
    pub has_debuff: Field<bool>,
    pub hexed: Field<bool>,
    pub magic_immune: Field<bool>,
    pub muted: Field<bool>,
    pub silenced: Field<bool>,
    pub smoked: Field<bool>,
    pub stunned: Field<bool>,
    /// `hero.talent_1` to `hero.talent_8`.
    pub talents: [Field<bool>; 8],
    /// `hero.permanent_buffs.<modifier>.stack_count`.
    pub permanent_buffs: Field<Vec<StackedBuff>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackedBuff {
    pub modifier: String,
    pub stack_count: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerExtras {
    pub player_slot: Field<i64>,
    pub team_slot: Field<i64>,
    pub commands_issued: Field<i64>,
    pub gold_reliable: Field<i64>,
    pub gold_unreliable: Field<i64>,
    pub gold_from_creep_kills: Field<i64>,
    pub gold_from_hero_kills: Field<i64>,
    pub gold_from_income: Field<i64>,
    pub gold_from_shared: Field<i64>,
    pub gold_from_summon_kills: Field<i64>,
    /// `player.kill_list.victimid_<n>`: how many times the own hero killed that player slot.
    pub kill_list: Field<Vec<VictimCount>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VictimCount {
    pub victim_id: u8,
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapExtras {
    pub game_time: Field<i64>,
    pub name: Field<String>,
    pub paused: Field<bool>,
    pub win_team: Field<WinTeam>,
    pub ward_purchase_cooldown: Field<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinTeam {
    None,
    Radiant,
    Dire,
}

/// Ability fields beyond those in `AbilityObservation`.
#[derive(Debug, Clone, PartialEq)]
pub struct AbilityExtras {
    /// Source `abilityN` index, 0 to 7.
    pub slot: u8,
    pub max_cooldown: Field<i64>,
    pub charges: Field<i64>,
    pub max_charges: Field<i64>,
    pub charge_cooldown: Field<i64>,
}

/// Item fields beyond those in `ItemObservation`, for every item key including the stash,
/// the second neutral slot and the preserved neutral slots.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemExtras {
    /// Source key, for example `slot3`, `stash0`, `teleport0`, `neutral1`, `preserved_neutral7`.
    pub key: String,
    pub empty: bool,
    pub item_level: Field<i64>,
    pub purchaser: Field<i64>,
    pub max_cooldown: Field<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObservedExtras {
    pub provider: ProviderExtras,
    pub hero: HeroExtras,
    pub player: PlayerExtras,
    pub map: MapExtras,
    pub abilities: Field<Vec<AbilityExtras>>,
    pub items: Field<Vec<ItemExtras>>,
}

/// Parse the extra fields from one admitted body. Callers must gate use on verified ownership.
pub fn parse_observed_extras(body: &Value) -> ObservedExtras {
    let provider = body.get("provider");
    let hero = body.get("hero");
    let player = body.get("player");
    let map = body.get("map");
    ObservedExtras {
        provider: ProviderExtras {
            name: text(provider, "name", 32),
            version: int(provider, "version", 0, 10_000_000),
            timestamp: int(provider, "timestamp", 0, 4_102_444_800),
        },
        hero: HeroExtras {
            id: int(hero, "id", 0, 1_000),
            xp: int(hero, "xp", 0, 10_000_000),
            xpos: int(hero, "xpos", -50_000, 50_000),
            ypos: int(hero, "ypos", -50_000, 50_000),
            mana: int(hero, "mana", 0, 1_000_000),
            max_mana: int(hero, "max_mana", 0, 1_000_000),
            health_percent: int(hero, "health_percent", 0, 100),
            buyback_cost: int(hero, "buyback_cost", 0, 1_000_000),
            buyback_cooldown: int(hero, "buyback_cooldown", 0, 100_000),
            attributes_level: int(hero, "attributes_level", 0, 30),
            facet: int(hero, "facet", 0, 20),
            aghanims_scepter: boolean(hero, "aghanims_scepter"),
            aghanims_shard: boolean(hero, "aghanims_shard"),
            breaked: boolean(hero, "break"),
            disarmed: boolean(hero, "disarmed"),
            has_debuff: boolean(hero, "has_debuff"),
            hexed: boolean(hero, "hexed"),
            magic_immune: boolean(hero, "magicimmune"),
            muted: boolean(hero, "muted"),
            silenced: boolean(hero, "silenced"),
            smoked: boolean(hero, "smoked"),
            stunned: boolean(hero, "stunned"),
            talents: std::array::from_fn(|index| boolean(hero, &format!("talent_{}", index + 1))),
            permanent_buffs: permanent_buffs(hero),
        },
        player: PlayerExtras {
            player_slot: int(player, "player_slot", 0, 64),
            team_slot: int(player, "team_slot", 0, 64),
            commands_issued: int(player, "commands_issued", 0, 100_000_000),
            gold_reliable: int(player, "gold_reliable", 0, 10_000_000),
            gold_unreliable: int(player, "gold_unreliable", 0, 10_000_000),
            gold_from_creep_kills: int(player, "gold_from_creep_kills", 0, 10_000_000),
            gold_from_hero_kills: int(player, "gold_from_hero_kills", 0, 10_000_000),
            gold_from_income: int(player, "gold_from_income", 0, 10_000_000),
            gold_from_shared: int(player, "gold_from_shared", 0, 10_000_000),
            gold_from_summon_kills: int(player, "gold_from_summon_kills", 0, 10_000_000),
            kill_list: kill_list(player),
        },
        map: MapExtras {
            game_time: int(map, "game_time", -86_400, 86_400),
            name: text(map, "name", 64),
            paused: boolean(map, "paused"),
            win_team: win_team(map),
            ward_purchase_cooldown: int(map, "ward_purchase_cooldown", 0, 3_600),
        },
        abilities: ability_extras(body.get("abilities")),
        items: item_extras(body.get("items")),
    }
}

fn int(object: Option<&Value>, key: &str, min: i64, max: i64) -> Field<i64> {
    match object.and_then(Value::as_object).and_then(|o| o.get(key)) {
        None => Field::Missing,
        Some(Value::Number(number)) => match number.as_i64() {
            Some(value) if (min..=max).contains(&value) => Field::Value(value),
            _ => Field::Invalid,
        },
        Some(_) => Field::Invalid,
    }
}

fn boolean(object: Option<&Value>, key: &str) -> Field<bool> {
    match object.and_then(Value::as_object).and_then(|o| o.get(key)) {
        None => Field::Missing,
        Some(Value::Bool(value)) => Field::Value(*value),
        Some(_) => Field::Invalid,
    }
}

fn text(object: Option<&Value>, key: &str, max_bytes: usize) -> Field<String> {
    match object.and_then(Value::as_object).and_then(|o| o.get(key)) {
        None => Field::Missing,
        Some(Value::String(value))
            if !value.is_empty()
                && value.len() <= max_bytes
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_graphic() || byte == b' ') =>
        {
            Field::Value(value.clone())
        }
        Some(_) => Field::Invalid,
    }
}

fn win_team(map: Option<&Value>) -> Field<WinTeam> {
    match map
        .and_then(Value::as_object)
        .and_then(|o| o.get("win_team"))
    {
        None => Field::Missing,
        Some(Value::String(value)) => match value.as_str() {
            "none" => Field::Value(WinTeam::None),
            "radiant" => Field::Value(WinTeam::Radiant),
            "dire" => Field::Value(WinTeam::Dire),
            _ => Field::Invalid,
        },
        Some(_) => Field::Invalid,
    }
}

fn identifier(value: &str, max: usize) -> bool {
    (1..=max).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn permanent_buffs(hero: Option<&Value>) -> Field<Vec<StackedBuff>> {
    let Some(hero) = hero.and_then(Value::as_object) else {
        return Field::Missing;
    };
    let Some(block) = hero.get("permanent_buffs") else {
        return Field::Missing;
    };
    let Value::Object(buffs) = block else {
        return Field::Invalid;
    };
    let mut out = Vec::new();
    for (modifier, entry) in buffs {
        if out.len() == MAX_BUFFS {
            break;
        }
        if !identifier(modifier, 96) {
            return Field::Invalid;
        }
        match int(Some(entry), "stack_count", 0, 1_000_000) {
            Field::Value(stack_count) => out.push(StackedBuff {
                modifier: modifier.clone(),
                stack_count,
            }),
            _ => return Field::Invalid,
        }
    }
    out.sort_by(|a, b| a.modifier.cmp(&b.modifier));
    Field::Value(out)
}

fn kill_list(player: Option<&Value>) -> Field<Vec<VictimCount>> {
    let Some(player) = player.and_then(Value::as_object) else {
        return Field::Missing;
    };
    let Some(block) = player.get("kill_list") else {
        return Field::Missing;
    };
    let Value::Object(entries) = block else {
        return Field::Invalid;
    };
    let mut out = Vec::new();
    for (key, value) in entries {
        if out.len() == MAX_KILL_LIST {
            break;
        }
        let Some(victim_id) = key
            .strip_prefix("victimid_")
            .and_then(|digits| digits.parse::<u8>().ok())
            .filter(|id| *id <= 64)
        else {
            return Field::Invalid;
        };
        match value.as_i64().filter(|count| (0..=10_000).contains(count)) {
            Some(count) => out.push(VictimCount { victim_id, count }),
            None => return Field::Invalid,
        }
    }
    out.sort_by_key(|entry| entry.victim_id);
    Field::Value(out)
}

fn ability_extras(block: Option<&Value>) -> Field<Vec<AbilityExtras>> {
    let Some(block) = block else {
        return Field::Missing;
    };
    let Value::Object(object) = block else {
        return Field::Invalid;
    };
    let mut out: Vec<AbilityExtras> = Vec::new();
    for (key, value) in object {
        let Some(slot) = key
            .strip_prefix("ability")
            .and_then(|digits| digits.parse::<u8>().ok())
            .filter(|slot| usize::from(*slot) < MAX_ABILITIES)
        else {
            continue;
        };
        let entry = Some(value);
        out.push(AbilityExtras {
            slot,
            max_cooldown: int(entry, "max_cooldown", 0, 100_000),
            charges: int(entry, "charges", 0, 1_000),
            max_charges: int(entry, "max_charges", 0, 1_000),
            charge_cooldown: int(entry, "charge_cooldown", 0, 100_000),
        });
    }
    out.sort_by_key(|entry| entry.slot);
    Field::Value(out)
}

fn item_key_is_known(key: &str) -> bool {
    ["slot", "stash", "teleport", "neutral", "preserved_neutral"]
        .iter()
        .any(|prefix| {
            key.strip_prefix(prefix).is_some_and(|digits| {
                !digits.is_empty()
                    && digits.len() <= 3
                    && digits.bytes().all(|byte| byte.is_ascii_digit())
            })
        })
}

fn item_extras(block: Option<&Value>) -> Field<Vec<ItemExtras>> {
    let Some(block) = block else {
        return Field::Missing;
    };
    let Value::Object(object) = block else {
        return Field::Invalid;
    };
    let mut out: Vec<ItemExtras> = Vec::new();
    for (key, value) in object {
        if out.len() == MAX_ITEMS {
            break;
        }
        if !item_key_is_known(key) {
            continue;
        }
        let entry = Some(value);
        out.push(ItemExtras {
            key: key.clone(),
            empty: value.get("name").and_then(Value::as_str) == Some("empty"),
            item_level: int(entry, "item_level", 0, 100),
            purchaser: int(entry, "purchaser", 0, 64),
            max_cooldown: int(entry, "max_cooldown", 0, 100_000),
        });
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    Field::Value(out)
}

// ---- minimap hero objects (UI-027, last-seen enemy marks) ----

const MINIMAP_HERO_PREFIX: &str = "npc_dota_hero";
const MINIMAP_MAX_NAME_LEN: usize = 64;
const MINIMAP_MAX_OBJECTS: usize = 512;
const MINIMAP_MAX_ABS_COORD: i64 = 20_000;

/// One hero object of the `minimap` block, in world units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeroObject {
    pub unitname: String,
    /// GSI `team` value (2 radiant, 3 dire). Never trusted for roster membership.
    pub team: i64,
    pub x: i64,
    pub y: i64,
}

/// Hero objects of a `minimap` block. `None` when the block is absent or not an object, which is
/// unknown (not "nobody visible"). Objects that are not heroes, or that lack a field, are skipped.
pub fn heroes_from_block(block: Option<&Value>) -> Option<Vec<HeroObject>> {
    let object = block?.as_object()?;
    let mut keyed: Vec<(u64, &String, &Value)> = object
        .iter()
        .take(MINIMAP_MAX_OBJECTS)
        .map(|(key, value)| (object_index(key), key, value))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    let mut heroes = Vec::new();
    for (_, _, value) in keyed {
        let Some(unitname) = value.get("unitname").and_then(Value::as_str) else {
            continue;
        };
        if !unitname.starts_with(MINIMAP_HERO_PREFIX) || !valid_unitname(unitname) {
            continue;
        }
        let (Some(team), Some(x), Some(y)) = (
            value.get("team").and_then(Value::as_i64),
            value.get("xpos").and_then(Value::as_i64),
            value.get("ypos").and_then(Value::as_i64),
        ) else {
            continue;
        };
        if x.abs() > MINIMAP_MAX_ABS_COORD || y.abs() > MINIMAP_MAX_ABS_COORD {
            continue;
        }
        heroes.push(HeroObject {
            unitname: unitname.to_owned(),
            team,
            x,
            y,
        });
    }
    Some(heroes)
}

fn object_index(key: &str) -> u64 {
    key.strip_prefix('o')
        .and_then(|digits| digits.parse::<u64>().ok())
        .unwrap_or(u64::MAX)
}

fn valid_unitname(name: &str) -> bool {
    name.len() <= MINIMAP_MAX_NAME_LEN
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

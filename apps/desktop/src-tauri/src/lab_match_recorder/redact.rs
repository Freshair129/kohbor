//! Removes identifiers and other people's words from a GSI payload before it reaches disk.
//! `map.matchid` and `league.match_id` stay (owner approved keeping the match id on the machine).
//! Hero, item and ability names stay.

use serde_json::Value;

/// Removed wherever they occur, with their value.
const REMOVED_KEYS: [&str; 12] = [
    "auth",
    "token",
    "steamid",
    "steamid64",
    "steam_id",
    "accountid",
    "account_id",
    "message",
    "wearables",
    "pro_name",
    "personaname",
    "persona_name",
];
const PLAYER_BLOCKS: [&str; 3] = ["player", "players", "allplayers"];
/// Below a player block these carry game names, not people.
const GAME_NAME_BLOCKS: [&str; 3] = ["hero", "items", "abilities"];
const REDACTED: &str = "<redacted>";
const STEAM_ID64_MIN: u64 = 76_561_197_960_265_728;
const STEAM_ID64_MAX: u64 = STEAM_ID64_MIN + u32::MAX as u64;

pub(crate) fn redact(body: &mut Value) {
    drop_minimap_names(body, false);
    walk(body, false);
}

/// A minimap entry's `name` is a unit name in the documented examples. It is kept only when it is
/// one, so removing player names does not rest on that observation.
fn drop_minimap_names(value: &mut Value, inside: bool) {
    match value {
        Value::Object(map) => {
            if inside {
                map.retain(|key, child| {
                    key != "name" || child.as_str().is_some_and(|name| name.starts_with("npc_"))
                });
            }
            for (key, child) in map.iter_mut() {
                drop_minimap_names(child, inside || key == "minimap");
            }
        }
        Value::Array(items) => {
            for item in items {
                drop_minimap_names(item, inside);
            }
        }
        _ => {}
    }
}

fn walk(value: &mut Value, in_player: bool) {
    match value {
        Value::Object(map) => {
            // An object that carries an account identifier is a player, wherever it sits.
            let is_player = in_player
                || map.keys().any(|key| {
                    ["steamid", "accountid", "account_id"]
                        .iter()
                        .any(|id| key.eq_ignore_ascii_case(id))
                });
            map.retain(|key, _| {
                let removed = REMOVED_KEYS
                    .iter()
                    .any(|removed| key.eq_ignore_ascii_case(removed))
                    || (is_player && key == "name")
                    || has_steam_id(key);
                !removed
            });
            for (key, child) in map.iter_mut() {
                let below = if PLAYER_BLOCKS.contains(&key.as_str()) {
                    true
                } else {
                    is_player && !GAME_NAME_BLOCKS.contains(&key.as_str())
                };
                walk(child, below);
            }
        }
        Value::Array(items) => {
            for item in items {
                walk(item, in_player);
            }
        }
        Value::String(text) => {
            if has_steam_id(text) {
                *text = REDACTED.to_owned();
            }
        }
        Value::Number(number) => {
            if number
                .as_u64()
                .is_some_and(|n| (STEAM_ID64_MIN..=STEAM_ID64_MAX).contains(&n))
            {
                *value = Value::String(REDACTED.to_owned());
            }
        }
        Value::Null | Value::Bool(_) => {}
    }
}

/// A run of exactly 17 digits that starts like an individual SteamID64.
fn has_steam_id(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_digit())
        .any(|digits| digits.len() == 17 && digits.starts_with("7656119"))
}

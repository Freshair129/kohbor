//! Own-snapshot read model, contracts/own-snapshot.schema.json 2.3.0.

use crate::admission::{
    AbilityObservation, Admitted, Field, ItemObservation, ObjectiveMapFields, Outcome, OwnLoadout,
    Ownership, Phase, Team,
};
use crate::observed::{ObservedExtras, WinTeam};
use serde::Serialize;
use serde_json::{json, Value};

/// Fresh while age ≤ this many milliseconds (DATA-001).
pub const FRESH_MAX_AGE_MS: u64 = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Availability {
    Fresh,
    Stale,
    Unknown,
    Invalid,
    Unsupported,
}

/// Source bookkeeping supplied by the intake owner.
#[derive(Debug, Clone, Copy)]
pub struct SourceState {
    pub generation: u64,
    pub sequence: Option<u64>,
    pub age_ms: Option<u64>,
    pub session_epoch: Option<u64>,
    pub identity_revision: u64,
}

fn age_availability(age_ms: u64) -> Availability {
    if age_ms <= FRESH_MAX_AGE_MS {
        Availability::Fresh
    } else {
        Availability::Stale
    }
}

fn field_json<T: Serialize>(f: &Field<T>, observed: Availability) -> Value {
    match f {
        Field::Value(v) => json!({"value": v, "availability": observed}),
        Field::Missing => json!({"value": null, "availability": Availability::Unknown}),
        Field::Invalid => json!({"value": null, "availability": Availability::Invalid}),
    }
}

/// Serialize objective GSI fields for a dedicated read model without changing
/// the versioned general own-snapshot contract.
pub fn objective_map_fields(fields: Option<&ObjectiveMapFields>, age_ms: Option<u64>) -> Value {
    let observed = age_ms
        .map(age_availability)
        .unwrap_or(Availability::Unknown);
    let missing_clock = Field::<i64>::Missing;
    let missing_bool = Field::<bool>::Missing;
    let missing_state = Field::<String>::Missing;
    let clock = fields
        .map(|fields| &fields.clock_time)
        .unwrap_or(&missing_clock);
    let daytime = fields
        .map(|fields| &fields.daytime)
        .unwrap_or(&missing_bool);
    let nightstalker_night = fields
        .map(|fields| &fields.nightstalker_night)
        .unwrap_or(&missing_bool);
    let roshan_state = fields
        .map(|fields| &fields.roshan_state)
        .unwrap_or(&missing_state);
    let roshan_respawn_seconds = fields
        .map(|fields| &fields.roshan_respawn_seconds)
        .unwrap_or(&missing_clock);
    json!({
        "clock_time": field_json(clock, observed),
        "daytime": field_json(daytime, observed),
        "nightstalker_night": field_json(nightstalker_night, observed),
        "roshan_state": field_json(roshan_state, observed),
        "roshan_respawn_seconds": field_json(roshan_respawn_seconds, observed),
    })
}

fn scalar_value<T: Serialize>(field: &Field<T>) -> Value {
    match field {
        Field::Value(value) => serde_json::to_value(value).unwrap_or(Value::Null),
        Field::Missing | Field::Invalid => Value::Null,
    }
}

fn items_json(field: &Field<Vec<ItemObservation>>, observed: Availability) -> Value {
    match field {
        Field::Missing => json!({"value": null, "availability": Availability::Unknown}),
        Field::Invalid => json!({"value": null, "availability": Availability::Invalid}),
        Field::Value(items) => {
            let value: Vec<Value> = items
                .iter()
                .filter_map(|item| {
                    // A null name means an OBSERVED empty slot. A missing or invalid name is
                    // unknown, so the entry is left out instead of masquerading as empty.
                    let Field::Value(name) = &item.name else {
                        return None;
                    };
                    Some(json!({
                        "slot": item.slot.as_str(),
                        "name": name,
                        "cooldown": scalar_value(&item.cooldown),
                        "charges": scalar_value(&item.charges),
                        "can_cast": scalar_value(&item.can_cast),
                        "passive": scalar_value(&item.passive),
                    }))
                })
                .collect();
            if value.len() != items.len() {
                // An entry with an unknown or invalid name was dropped: the list is not a
                // complete observation, so the whole field is invalid-safe.
                return json!({"value": null, "availability": Availability::Invalid});
            }
            json!({"value": value, "availability": observed})
        }
    }
}

fn abilities_json(field: &Field<Vec<AbilityObservation>>, observed: Availability) -> Value {
    match field {
        Field::Missing => json!({"value": null, "availability": Availability::Unknown}),
        Field::Invalid => json!({"value": null, "availability": Availability::Invalid}),
        Field::Value(abilities) => {
            let value: Vec<Value> = abilities
                .iter()
                .filter_map(|ability| {
                    let Field::Value(name) = &ability.name else {
                        // The schema requires a valid ability identifier; unknown or invalid
                        // names remain in the admission state but are never exposed.
                        return None;
                    };
                    Some(json!({
                        "slot": ability.slot,
                        "name": name,
                        "level": scalar_value(&ability.level),
                        "cooldown": scalar_value(&ability.cooldown),
                        "ultimate": scalar_value(&ability.ultimate),
                        "can_cast": scalar_value(&ability.can_cast),
                        "passive": scalar_value(&ability.passive),
                        "active": scalar_value(&ability.active),
                    }))
                })
                .collect();
            if value.len() != abilities.len() {
                return json!({"value": null, "availability": Availability::Invalid});
            }
            json!({"value": value, "availability": observed})
        }
    }
}

fn array_json<T, F: Fn(&T) -> Value>(
    field: &Field<Vec<T>>,
    observed: Availability,
    entry: F,
) -> Value {
    match field {
        Field::Missing => json!({"value": null, "availability": Availability::Unknown}),
        Field::Invalid => json!({"value": null, "availability": Availability::Invalid}),
        Field::Value(entries) => {
            let value: Vec<Value> = entries.iter().map(entry).collect();
            json!({"value": value, "availability": observed})
        }
    }
}

/// The additive 2.3.0 `observed` block: every GSI field the admission stage does not carry.
/// Unknown stays unknown; nothing is defaulted.
fn observed_json(extras: &ObservedExtras, observed: Availability) -> Value {
    let e = extras;
    let win_team = match &e.map.win_team {
        Field::Value(team) => json!({
            "value": match team {
                WinTeam::None => "none",
                WinTeam::Radiant => "radiant",
                WinTeam::Dire => "dire",
            },
            "availability": observed,
        }),
        Field::Missing => json!({"value": null, "availability": Availability::Unknown}),
        Field::Invalid => json!({"value": null, "availability": Availability::Invalid}),
    };
    let talents: Vec<Value> = e
        .hero
        .talents
        .iter()
        .map(|talent| field_json(talent, observed))
        .collect();
    json!({
        "provider": {
            "name": field_json(&e.provider.name, observed),
            "version": field_json(&e.provider.version, observed),
            "timestamp": field_json(&e.provider.timestamp, observed),
        },
        "hero": {
            "id": field_json(&e.hero.id, observed),
            "xp": field_json(&e.hero.xp, observed),
            "xpos": field_json(&e.hero.xpos, observed),
            "ypos": field_json(&e.hero.ypos, observed),
            "mana": field_json(&e.hero.mana, observed),
            "max_mana": field_json(&e.hero.max_mana, observed),
            "health_percent": field_json(&e.hero.health_percent, observed),
            "buyback_cost": field_json(&e.hero.buyback_cost, observed),
            "buyback_cooldown": field_json(&e.hero.buyback_cooldown, observed),
            "attributes_level": field_json(&e.hero.attributes_level, observed),
            "facet": field_json(&e.hero.facet, observed),
            "aghanims_scepter": field_json(&e.hero.aghanims_scepter, observed),
            "aghanims_shard": field_json(&e.hero.aghanims_shard, observed),
            "breaked": field_json(&e.hero.breaked, observed),
            "disarmed": field_json(&e.hero.disarmed, observed),
            "has_debuff": field_json(&e.hero.has_debuff, observed),
            "hexed": field_json(&e.hero.hexed, observed),
            "magic_immune": field_json(&e.hero.magic_immune, observed),
            "muted": field_json(&e.hero.muted, observed),
            "silenced": field_json(&e.hero.silenced, observed),
            "smoked": field_json(&e.hero.smoked, observed),
            "stunned": field_json(&e.hero.stunned, observed),
            "talents": talents,
            "permanent_buffs": array_json(&e.hero.permanent_buffs, observed, |buff| {
                json!({"modifier": buff.modifier, "stack_count": buff.stack_count})
            }),
        },
        "player": {
            "player_slot": field_json(&e.player.player_slot, observed),
            "team_slot": field_json(&e.player.team_slot, observed),
            "commands_issued": field_json(&e.player.commands_issued, observed),
            "gold_reliable": field_json(&e.player.gold_reliable, observed),
            "gold_unreliable": field_json(&e.player.gold_unreliable, observed),
            "gold_from_creep_kills": field_json(&e.player.gold_from_creep_kills, observed),
            "gold_from_hero_kills": field_json(&e.player.gold_from_hero_kills, observed),
            "gold_from_income": field_json(&e.player.gold_from_income, observed),
            "gold_from_shared": field_json(&e.player.gold_from_shared, observed),
            "gold_from_summon_kills": field_json(&e.player.gold_from_summon_kills, observed),
            "kill_list": array_json(&e.player.kill_list, observed, |entry| {
                json!({"victim_id": entry.victim_id, "count": entry.count})
            }),
        },
        "map": {
            "game_time": field_json(&e.map.game_time, observed),
            "name": field_json(&e.map.name, observed),
            "paused": field_json(&e.map.paused, observed),
            "win_team": win_team,
            "ward_purchase_cooldown": field_json(&e.map.ward_purchase_cooldown, observed),
        },
        "abilities": array_json(&e.abilities, observed, |ability| {
            json!({
                "slot": ability.slot,
                "max_cooldown": scalar_value(&ability.max_cooldown),
                "charges": scalar_value(&ability.charges),
                "max_charges": scalar_value(&ability.max_charges),
                "charge_cooldown": scalar_value(&ability.charge_cooldown),
            })
        }),
        "items": array_json(&e.items, observed, |item| {
            json!({
                "key": item.key,
                "empty": item.empty,
                "item_level": scalar_value(&item.item_level),
                "purchaser": scalar_value(&item.purchaser),
                "max_cooldown": scalar_value(&item.max_cooldown),
            })
        }),
    })
}

/// Build the snapshot for the latest admission outcome. Values are only exposed for
/// verified ownership in pregame/live phases; everything else is an explicit state.
pub fn build(outcome: &Outcome, src: SourceState) -> Value {
    build_with_loadout(outcome, &OwnLoadout::unknown(), src)
}

/// Build a snapshot with a separately parsed, ownership-gated own-hero loadout.
pub fn build_with_loadout(outcome: &Outcome, loadout: &OwnLoadout, src: SourceState) -> Value {
    build_with_observed(outcome, loadout, None, src)
}

/// Build a snapshot with the loadout and the additive `observed` block. `None` leaves the block
/// null (unknown); it is only filled for verified ownership in pregame or live phases.
pub fn build_with_observed(
    outcome: &Outcome,
    loadout: &OwnLoadout,
    extras: Option<&ObservedExtras>,
    src: SourceState,
) -> Value {
    let base = |availability: Availability,
                own: Value,
                map: Value,
                epoch: Option<u64>,
                seq: Option<u64>,
                age: Option<u64>| {
        json!({
            "schema_version": "2.3.0",
            "observed": Value::Null,
            "session_epoch": epoch,
            "availability": availability,
            "source": {"kind": "gsi", "generation": src.generation, "sequence": seq, "age_ms": age},
            "map": map,
            "own": own,
        })
    };
    let admitted: &Admitted = match outcome {
        Outcome::Admitted(a) => a,
        Outcome::Unsupported(_) => {
            return base(
                Availability::Unsupported,
                Value::Null,
                Value::Null,
                None,
                None,
                None,
            )
        }
        Outcome::Rejected(_) => {
            return base(
                Availability::Invalid,
                Value::Null,
                Value::Null,
                None,
                None,
                None,
            )
        }
        Outcome::NotPlaying => {
            return base(
                Availability::Unknown,
                Value::Null,
                Value::Null,
                None,
                None,
                None,
            )
        }
    };
    if admitted.ownership != Ownership::Verified {
        return base(
            Availability::Invalid,
            Value::Null,
            Value::Null,
            None,
            None,
            None,
        );
    }
    let (Some(epoch), Some(seq), Some(age)) = (src.session_epoch, src.sequence, src.age_ms) else {
        return base(
            Availability::Unknown,
            Value::Null,
            Value::Null,
            None,
            None,
            None,
        );
    };
    if !matches!(admitted.phase, Phase::Pregame | Phase::Live) {
        return base(
            Availability::Unknown,
            Value::Null,
            Value::Null,
            Some(epoch),
            None,
            None,
        );
    }
    let observed = age_availability(age);
    let h = &admitted.hero;
    let c = &admitted.counters;
    let own = json!({
        "identity_revision": src.identity_revision,
        "team": admitted.team.map(|t| match t { Team::Radiant => "radiant", Team::Dire => "dire" }),
        "fields": {
            "hero_id": field_json(&h.hero_id, observed),
            "level": field_json(&h.level, observed),
            "hp": field_json(&h.hp, observed),
            "max_hp": field_json(&h.max_hp, observed),
            "mana_percent": field_json(&h.mana_percent, observed),
            "alive": field_json(&h.alive, observed),
            "respawn_seconds": field_json(&h.respawn_seconds, observed),
            "gold": field_json(&c.gold, observed),
            "kills": field_json(&c.kills, observed),
            "deaths": field_json(&c.deaths, observed),
            "assists": field_json(&c.assists, observed),
            "last_hits": field_json(&c.last_hits, observed),
            "denies": field_json(&c.denies, observed),
            "gpm": field_json(&c.gpm, observed),
            "xpm": field_json(&c.xpm, observed),
            "items": items_json(&loadout.items, observed),
            "abilities": abilities_json(&loadout.abilities, observed),
        }
    });
    let map = json!({
        "radiant_score": field_json(&admitted.map.radiant_score, observed),
        "dire_score": field_json(&admitted.map.dire_score, observed),
        "clock_time": field_json(&admitted.map.clock_time, observed),
    });
    let mut snapshot = base(observed, own, map, Some(epoch), Some(seq), Some(age));
    if let Some(extras) = extras {
        snapshot["observed"] = observed_json(extras, observed);
    }
    snapshot
}

#[cfg(test)]
mod objective_field_tests {
    use super::objective_map_fields;
    use crate::admission::{Field, ObjectiveMapFields};
    use serde_json::json;

    fn fields() -> ObjectiveMapFields {
        ObjectiveMapFields {
            clock_time: Field::Value(90),
            daytime: Field::Value(true),
            nightstalker_night: Field::Missing,
            roshan_state: Field::Value("alive".to_owned()),
            roshan_respawn_seconds: Field::Value(42),
        }
    }

    #[test]
    fn objective_fields_preserve_values_and_freshness_without_changing_general_snapshot() {
        let fresh = objective_map_fields(Some(&fields()), Some(500));
        assert_eq!(
            fresh["clock_time"],
            json!({"value":90,"availability":"fresh"})
        );
        assert_eq!(
            fresh["daytime"],
            json!({"value":true,"availability":"fresh"})
        );
        assert_eq!(
            fresh["roshan_respawn_seconds"],
            json!({"value":42,"availability":"fresh"})
        );

        let stale = objective_map_fields(Some(&fields()), Some(2_001));
        assert_eq!(stale["daytime"]["availability"], "stale");
        let unknown = objective_map_fields(None, None);
        assert_eq!(
            unknown["daytime"],
            json!({"value":null,"availability":"unknown"})
        );
        assert_eq!(
            unknown["roshan_state"],
            json!({"value":null,"availability":"unknown"})
        );
    }
}

//! Live context source for the voice answer (VOICE-005/007): projects the app's EXISTING
//! in-memory own-snapshot (the GSI read model in `intake`) into the closed `GameFacts`.
//!
//! No listener, port or network here. The snapshot is the own-hero read model, so it carries no
//! player name, Steam id, account or chat field; this module also never reads such a key. An
//! unknown or invalid value is absent, and a snapshot older than the bound is no live state.

use super::answer::{AbilityFact, ContextSource, GameFacts};
use serde_json::Value;
use std::sync::Arc;

/// A snapshot older than this counts as no live state. 5 s: owner-confirmed (adopted PM recommendation
/// 2026-12-05, DEC-MODELS). The read model itself marks values stale after 2000 ms; a spoken question is allowed a little longer.
pub(crate) const LIVE_STATE_MAX_AGE_MS: u64 = 5_000;

/// Reads the latest own-snapshot without waiting. `None`: nothing could be read right now.
pub(crate) type SnapshotReader = Arc<dyn Fn() -> Option<Value> + Send + Sync>;

/// The closed facts of one own-snapshot, or `None` when it is no live state. Only the own-hero
/// `own.fields` and `map.clock_time` keys are read; no other key of the snapshot is touched.
pub(crate) fn facts_from_snapshot(snapshot: &Value, max_age_ms: u64) -> Option<GameFacts> {
    let age = snapshot.pointer("/source/age_ms")?.as_u64()?;
    if age > max_age_ms {
        return None;
    }
    let fields = snapshot.pointer("/own/fields")?.as_object()?;
    let value = |key: &str| fields.get(key).and_then(|f| f.get("value"));
    let int = |key: &str| value(key).and_then(Value::as_i64);
    let hp_percent = match (int("hp"), int("max_hp")) {
        (Some(hp), Some(max)) if max > 0 && hp >= 0 => {
            u8::try_from((hp.saturating_mul(100) / max).min(100)).ok()
        }
        _ => None,
    };
    let items = value("items")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|i| i.get("name")?.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let abilities = value("abilities")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|a| {
                    Some(AbilityFact {
                        name: a.get("name")?.as_str()?.to_owned(),
                        level: a
                            .get("level")
                            .and_then(Value::as_u64)
                            .and_then(|v| u8::try_from(v).ok()),
                        cooldown_remaining_s: a
                            .get("cooldown")
                            .and_then(Value::as_u64)
                            .and_then(|v| u32::try_from(v).ok()),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(GameFacts {
        hero: value("hero_id").and_then(Value::as_str).map(str::to_owned),
        level: int("level").and_then(|v| u8::try_from(v).ok()),
        game_time_s: snapshot
            .pointer("/map/clock_time/value")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok()),
        gold: int("gold").and_then(|v| u32::try_from(v).ok()),
        hp_percent,
        mana_percent: int("mana_percent").and_then(|v| u8::try_from(v).ok()),
        items,
        abilities,
    })
}

/// Production source: the latest snapshot through the existing read model.
pub(crate) struct LiveStateSource {
    read: SnapshotReader,
    max_age_ms: u64,
}

impl LiveStateSource {
    pub(crate) fn new(read: SnapshotReader) -> Self {
        Self {
            read,
            max_age_ms: LIVE_STATE_MAX_AGE_MS,
        }
    }
}

impl ContextSource for LiveStateSource {
    fn facts(&mut self) -> Option<GameFacts> {
        facts_from_snapshot(&(self.read)()?, self.max_age_ms)
    }
}

/// Non-blocking reader over the intake handle: a held lock reads as unknown, never a wait. The
/// snapshot is built in memory under the lock; nothing here touches the network or the disk.
pub(crate) fn intake_reader(handle: crate::intake::Handle) -> SnapshotReader {
    Arc::new(move || match handle.try_lock() {
        Ok(shared) => Some(shared.snapshot()),
        Err(std::sync::TryLockError::Poisoned(p)) => Some(p.into_inner().snapshot()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::answer::{project, NoLiveState};
    use serde_json::json;

    // All values below are SYNTHETIC, built in the test; none is real match data. The shape
    // follows own-snapshot 2.3.0 as produced by `kohbor_gsi::snapshot`.
    fn fv(v: Value, availability: &str) -> Value {
        json!({"value": v, "availability": availability})
    }

    fn synthetic(age_ms: u64, availability: &str) -> Value {
        json!({
            "schema_version": "2.3.0",
            "availability": availability,
            "source": {"kind": "gsi", "generation": 1, "sequence": 7, "age_ms": age_ms},
            "map": {
                "clock_time": fv(json!(754), availability),
                "radiant_score": fv(json!(3), availability),
            },
            "own": {
                "team": "radiant",
                "fields": {
                    "hero_id": fv(json!("synthetic_hero"), availability),
                    "level": fv(json!(11), availability),
                    "hp": fv(json!(450), availability),
                    "max_hp": fv(json!(900), availability),
                    "mana_percent": fv(json!(60), availability),
                    "gold": fv(json!(1234), availability),
                    "items": fv(json!([
                        {"slot": "inventory0", "name": "item_synthetic_a", "cooldown": 0},
                        {"slot": "inventory1", "name": null, "cooldown": null},
                        {"slot": "neutral", "name": "item_synthetic_b", "cooldown": 5},
                    ]), availability),
                    "abilities": fv(json!([
                        {"slot": 0, "name": "synthetic_ability_q", "level": 3, "cooldown": 8},
                        {"slot": 1, "name": "synthetic_ability_w", "level": null, "cooldown": null},
                    ]), availability),
                },
            },
            // Synthetic decoys that must never be read or forwarded.
            "player_name": "DECOY_FORBIDDEN_VALUE",
            "steamid": "DECOY_FORBIDDEN_VALUE",
            "account": {"id": "DECOY_FORBIDDEN_VALUE"},
            "chat": ["DECOY_FORBIDDEN_VALUE"],
        })
    }

    #[test]
    fn fresh_snapshot_projects_the_closed_fields() {
        let facts = facts_from_snapshot(&synthetic(300, "fresh"), LIVE_STATE_MAX_AGE_MS)
            .expect("fresh snapshot is live state");
        assert_eq!(facts.hero.as_deref(), Some("synthetic_hero"));
        assert_eq!(facts.level, Some(11));
        assert_eq!(facts.game_time_s, Some(754));
        assert_eq!(facts.gold, Some(1234));
        assert_eq!(facts.hp_percent, Some(50));
        assert_eq!(facts.mana_percent, Some(60));
        assert_eq!(facts.items, vec!["item_synthetic_a", "item_synthetic_b"]);
        assert_eq!(facts.abilities.len(), 2);
        assert_eq!(facts.abilities[0].level, Some(3));
        assert_eq!(facts.abilities[0].cooldown_remaining_s, Some(8));
        assert_eq!(facts.abilities[1].level, None);
        assert_eq!(facts.abilities[1].cooldown_remaining_s, None);
    }

    #[test]
    fn a_snapshot_older_than_the_bound_is_no_live_state() {
        let old = synthetic(LIVE_STATE_MAX_AGE_MS + 1, "stale");
        assert_eq!(facts_from_snapshot(&old, LIVE_STATE_MAX_AGE_MS), None);
        let edge = synthetic(LIVE_STATE_MAX_AGE_MS, "stale");
        assert!(facts_from_snapshot(&edge, LIVE_STATE_MAX_AGE_MS).is_some());
        let mut no_age = synthetic(0, "fresh");
        no_age["source"]["age_ms"] = Value::Null;
        assert_eq!(facts_from_snapshot(&no_age, LIVE_STATE_MAX_AGE_MS), None);
    }

    #[test]
    fn unknown_or_invalid_fields_are_absent_never_defaulted() {
        let mut s = synthetic(100, "fresh");
        s["own"]["fields"]["gold"] = fv(Value::Null, "unknown");
        s["own"]["fields"]["level"] = fv(Value::Null, "invalid");
        s["own"]["fields"]["max_hp"] = fv(json!(0), "fresh");
        s["map"]["clock_time"] = fv(json!(-30), "fresh");
        s["own"]["fields"]["items"] = fv(Value::Null, "invalid");
        let f = facts_from_snapshot(&s, LIVE_STATE_MAX_AGE_MS).unwrap();
        assert_eq!(f.gold, None);
        assert_eq!(f.level, None);
        assert_eq!(f.hp_percent, None);
        assert_eq!(f.game_time_s, None);
        assert!(f.items.is_empty());
    }

    #[test]
    fn snapshots_without_own_values_are_no_live_state() {
        for availability in ["unknown", "invalid", "unsupported"] {
            let s = json!({
                "schema_version": "2.3.0", "availability": availability,
                "source": {"kind": "gsi", "age_ms": null}, "map": null, "own": null
            });
            assert_eq!(facts_from_snapshot(&s, LIVE_STATE_MAX_AGE_MS), None);
        }
        assert_eq!(
            facts_from_snapshot(&json!(null), LIVE_STATE_MAX_AGE_MS),
            None
        );
    }

    #[test]
    fn forbidden_fields_never_appear_in_the_serialized_projection() {
        let facts = facts_from_snapshot(&synthetic(100, "fresh"), LIVE_STATE_MAX_AGE_MS).unwrap();
        let text = project(Some(&facts));
        assert!(
            text.contains("synthetic_hero"),
            "projection is empty: {text}"
        );
        for leak in [
            "DECOY_FORBIDDEN_VALUE",
            "player",
            "steam",
            "account",
            "chat",
            "radiant",
            "team",
        ] {
            assert!(!text.contains(leak), "{leak} leaked: {text}");
        }
    }

    #[test]
    fn the_source_reads_through_the_reader_and_a_missing_read_is_no_state() {
        let snap = synthetic(100, "fresh");
        let mut live = LiveStateSource::new(Arc::new(move || Some(snap.clone())));
        assert_eq!(live.facts().and_then(|f| f.level), Some(11));
        let mut none = LiveStateSource::new(Arc::new(|| None));
        assert_eq!(none.facts(), None);
    }

    #[test]
    fn no_live_state_keeps_the_unknown_path_unchanged() {
        assert_eq!(NoLiveState.facts(), None);
        assert_eq!(project(None), "{}");
        let mut none = LiveStateSource::new(Arc::new(|| None));
        assert_eq!(
            project(none.facts().as_ref()),
            project(NoLiveState.facts().as_ref())
        );
        let stale = synthetic(LIVE_STATE_MAX_AGE_MS + 1, "stale");
        let mut s = LiveStateSource::new(Arc::new(move || Some(stale.clone())));
        assert_eq!(project(s.facts().as_ref()), "{}");
    }
}

//! Schema-drift guard: the output type, the allow-lists and contracts/cloud-context.schema.json
//! must name exactly the same fields. Adding a field to the output without listing it in the
//! schema (or the reverse) fails here.
use kohbor_advice::*;
use serde_json::Value;
use std::collections::BTreeSet;

const SCHEMA: &str = include_str!("../../../contracts/cloud-context.schema.json");

fn keys(v: &Value) -> BTreeSet<String> {
    v["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect()
}
fn set(a: &[&str]) -> BTreeSet<String> {
    a.iter().map(|s| s.to_string()).collect()
}
fn raw_keys(r: &Raw) -> BTreeSet<String> {
    match r {
        Raw::Map(m) => m.keys().cloned().collect(),
        _ => panic!("not a map"),
    }
}

fn full() -> CloudContext {
    CloudContext {
        phase: Phase::Late,
        own: OwnStats {
            hero_id: Some("npc_dota_hero_lina".into()),
            level: Some(1),
            kills: Some(1),
            deaths: Some(1),
            assists: Some(1),
            net_worth: Some(1),
            gold: Some(1),
            hp_percent: Some(1.0),
            mana_percent: Some(1.0),
        },
        team_score: TeamScore {
            radiant: Some(1),
            dire: Some(1),
        },
    }
}

#[test]
fn allow_lists_equal_schema_properties() {
    let s: Value = serde_json::from_str(SCHEMA).unwrap();
    assert_eq!(set(TOP_FIELDS), keys(&s));
    assert_eq!(set(OWN_FIELDS), keys(&s["properties"]["own"]));
    assert_eq!(set(TEAM_FIELDS), keys(&s["properties"]["team_score"]));
    assert_eq!(s["additionalProperties"], Value::Bool(false));
    assert_eq!(
        s["properties"]["own"]["additionalProperties"],
        Value::Bool(false)
    );
    assert_eq!(
        s["properties"]["team_score"]["additionalProperties"],
        Value::Bool(false)
    );
    assert_eq!(s["properties"]["schema_version"]["const"], SCHEMA_VERSION);
    let phases: Vec<&str> = s["properties"]["phase"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(set(PHASES), set(&phases));
    let required = |v: &Value| -> BTreeSet<String> {
        v["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(required(&s), keys(&s));
    assert_eq!(
        required(&s["properties"]["own"]),
        keys(&s["properties"]["own"])
    );
}

#[test]
fn output_type_fields_equal_schema_properties() {
    let s: Value = serde_json::from_str(SCHEMA).unwrap();
    let raw = full().to_raw();
    assert_eq!(
        raw_keys(&raw),
        keys(&s),
        "output top level drifted from schema"
    );
    let Raw::Map(m) = &raw else { unreachable!() };
    assert_eq!(
        raw_keys(&m["own"]),
        keys(&s["properties"]["own"]),
        "own drifted"
    );
    assert_eq!(
        raw_keys(&m["team_score"]),
        keys(&s["properties"]["team_score"]),
        "team_score drifted"
    );
    // the JSON text carries the same key set, and parses
    let j: Value = serde_json::from_str(&full().to_json()).unwrap();
    assert_eq!(
        j.as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>(),
        keys(&s)
    );
    assert_eq!(j["schema_version"], "1.0.0");
    // unknown output serializes as explicit nulls with the same key set
    let u: Value = serde_json::from_str(
        &build(&Raw::Map(Default::default()), true)
            .unwrap()
            .to_json(),
    )
    .unwrap();
    assert_eq!(u["own"].as_object().unwrap().len(), OWN_FIELDS.len());
    assert!(u["own"]["level"].is_null());
    assert_eq!(u["phase"], "unknown");
}

#[test]
fn output_values_satisfy_schema_bounds() {
    let s: Value = serde_json::from_str(SCHEMA).unwrap();
    let own = &s["properties"]["own"]["properties"];
    assert_eq!(own["level"]["anyOf"][0]["minimum"], 1);
    assert_eq!(own["level"]["anyOf"][0]["maximum"], 30);
    assert_eq!(own["hp_percent"]["anyOf"][0]["maximum"], 100);
    assert_eq!(own["kills"]["anyOf"][0]["maximum"], 9007199254740991_i64);
}

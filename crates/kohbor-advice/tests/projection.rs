use kohbor_advice::*;
use std::collections::BTreeMap;

fn map(items: Vec<(&str, Raw)>) -> Raw {
    Raw::Map(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}
fn t(s: &str) -> Raw {
    Raw::Text(s.to_string())
}

/// A local state that also holds everything the requirement forbids.
fn rich_state() -> Raw {
    map(vec![
        ("phase", t("mid")),
        ("match_id", t("8123456789")),
        ("account_id", t("76561198000000000")),
        ("player_name", t("SomePlayer")),
        ("clock_time", Raw::Int(1234)),
        ("transcript", t("how do I win lane")),
        ("memory", map(vec![("note", t("always dies"))])),
        (
            "enemy",
            map(vec![("hero", t("npc_dota_hero_axe")), ("x", Raw::Int(5))]),
        ),
        (
            "own",
            map(vec![
                ("hero_id", t("npc_dota_hero_lina")),
                ("level", Raw::Int(12)),
                ("kills", Raw::Int(4)),
                ("deaths", Raw::Int(2)),
                ("assists", Raw::Int(7)),
                ("net_worth", Raw::Int(9000)),
                ("gold", Raw::Int(600)),
                ("hp_percent", Raw::Float(55.5)),
                ("mana_percent", Raw::Int(80)),
                ("items", t("item_blink")),
                ("steamid", t("76561198000000000")),
                ("name", t("SomePlayer")),
            ]),
        ),
        (
            "team_score",
            map(vec![
                ("radiant", Raw::Int(10)),
                ("dire", Raw::Int(8)),
                ("roster", t("a,b,c")),
            ]),
        ),
    ])
}

#[test]
fn consent_off_refuses_to_build() {
    assert_eq!(
        build(&rich_state(), false),
        Err(ProjectionError::ConsentOff)
    );
    assert_eq!(
        build(&Raw::Int(1), false),
        Err(ProjectionError::ConsentOff),
        "consent is checked before the input is even looked at"
    );
}

#[test]
fn non_map_input_is_invalid() {
    assert_eq!(build(&Raw::Null, true), Err(ProjectionError::InvalidInput));
}

#[test]
fn allowed_fields_pass_and_extras_never_appear() {
    let ctx = build(&rich_state(), true).unwrap();
    assert_eq!(ctx.phase, Phase::Mid);
    assert_eq!(ctx.own.hero_id.as_deref(), Some("npc_dota_hero_lina"));
    assert_eq!(ctx.own.level, Some(12));
    assert_eq!(ctx.own.hp_percent, Some(55.5));
    assert_eq!(ctx.own.mana_percent, Some(80.0));
    assert_eq!(ctx.team_score.dire, Some(8));
    let json = ctx.to_json();
    for forbidden in [
        "8123456789",
        "76561198000000000",
        "SomePlayer",
        "1234",
        "how do I win",
        "always dies",
        "axe",
        "item_blink",
        "a,b,c",
        "match_id",
        "account_id",
        "steamid",
        "roster",
        "enemy",
        "items",
        "memory",
        "transcript",
        "clock",
    ] {
        assert!(!json.contains(forbidden), "leaked {forbidden}: {json}");
    }
    assert_eq!(validate_wire(&ctx.to_raw()), Ok(()));
}

#[test]
fn missing_or_bad_values_stay_unknown_never_zero() {
    let ctx = build(&map(vec![]), true).unwrap();
    assert_eq!(ctx.phase, Phase::Unknown);
    assert_eq!(ctx.own, OwnStats::default());
    assert_eq!(ctx.team_score, TeamScore::default());
    let json = ctx.to_json();
    assert!(
        json.contains("\"level\":null") && json.contains("\"gold\":null"),
        "{json}"
    );
    assert!(
        !json.contains(":0"),
        "no default masquerading as measurement: {json}"
    );

    let bad = map(vec![
        ("phase", t("lategame")),
        (
            "own",
            map(vec![
                ("hero_id", t("Npc_Dota_Hero_Lina")),
                ("level", Raw::Int(31)),
                ("kills", Raw::Int(-1)),
                ("deaths", Raw::Float(2.5)),
                ("assists", t("7")),
                ("net_worth", Raw::Int(9_007_199_254_740_992)),
                ("gold", Raw::Null),
                ("hp_percent", Raw::Float(100.5)),
                ("mana_percent", Raw::Float(f64::NAN)),
            ]),
        ),
        ("team_score", Raw::Int(3)),
    ]);
    let ctx = build(&bad, true).unwrap();
    assert_eq!(ctx.phase, Phase::Unknown);
    assert_eq!(ctx.own, OwnStats::default());
    assert_eq!(ctx.team_score, TeamScore::default());
}

#[test]
fn boundaries_of_schema_ranges() {
    let s = map(vec![(
        "own",
        map(vec![
            ("level", Raw::Int(1)),
            ("kills", Raw::Int(0)),
            ("net_worth", Raw::Int(9_007_199_254_740_991)),
            ("hp_percent", Raw::Int(0)),
            ("mana_percent", Raw::Float(100.0)),
            ("hero_id", t("npc_dota_hero_a")),
        ]),
    )]);
    let ctx = build(&s, true).unwrap();
    assert_eq!(ctx.own.level, Some(1));
    assert_eq!(ctx.own.kills, Some(0));
    assert_eq!(ctx.own.net_worth, Some(9_007_199_254_740_991));
    assert_eq!(ctx.own.hp_percent, Some(0.0));
    assert_eq!(ctx.own.mana_percent, Some(100.0));
    assert!(ctx.own.hero_id.is_some());
    let long = format!("npc_dota_hero_{}", "a".repeat(101));
    let s = map(vec![("own", map(vec![("hero_id", Raw::Text(long))]))]);
    assert_eq!(build(&s, true).unwrap().own.hero_id, None);
}

#[test]
fn validate_wire_rejects_extra_fields() {
    let mut wire = match build(&rich_state(), true).unwrap().to_raw() {
        Raw::Map(m) => m,
        _ => panic!(),
    };
    assert_eq!(validate_wire(&Raw::Map(wire.clone())), Ok(()));
    wire.insert("enemy".into(), Raw::Int(1));
    assert!(validate_wire(&Raw::Map(wire.clone())).is_err());
    wire.remove("enemy");
    if let Some(Raw::Map(own)) = wire.get_mut("own") {
        own.insert("items".into(), t("x"));
    }
    assert!(validate_wire(&Raw::Map(wire.clone())).is_err());
    if let Some(Raw::Map(own)) = wire.get_mut("own") {
        own.remove("items");
        own.remove("gold");
    }
    assert!(
        validate_wire(&Raw::Map(wire)).is_err(),
        "required field missing"
    );
    // out-of-range value and wrong schema_version
    let mut wire = match build(&rich_state(), true).unwrap().to_raw() {
        Raw::Map(m) => m,
        _ => panic!(),
    };
    if let Some(Raw::Map(own)) = wire.get_mut("own") {
        own.insert("level".into(), Raw::Int(99));
    }
    assert!(validate_wire(&Raw::Map(wire.clone())).is_err());
    let mut ok: BTreeMap<String, Raw> = match build(&rich_state(), true).unwrap().to_raw() {
        Raw::Map(m) => m,
        _ => panic!(),
    };
    ok.insert("schema_version".into(), t("2.0.0"));
    assert!(validate_wire(&Raw::Map(ok)).is_err());
}

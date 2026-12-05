use kohbor_gsi::config::{GsiConfig, DATA_BLOCKS};
use serde_json::Value;

const TOKEN: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNO-_";
const EXPECTED_BLOCKS: &[&str] = &[
    "provider",
    "map",
    "player",
    "hero",
    "abilities",
    "items",
    "buildings",
    "draft",
    "wearables",
    "events",
    "minimap",
    "roshan",
    "couriers",
    "neutralitems",
    "league",
];

#[test]
fn the_requested_data_blocks_match_the_owner_decision_in_order() {
    assert_eq!(DATA_BLOCKS, EXPECTED_BLOCKS);
    assert!(!DATA_BLOCKS.contains(&"allplayers"));
}

#[test]
fn rendered_configuration_requests_each_decided_block_once_and_no_others() {
    let config = GsiConfig {
        display_name: "Kohbor",
        slug: "kohbor",
        port: 3001,
        token: TOKEN,
        data_blocks: &DATA_BLOCKS,
    };
    let rendered = config.render().unwrap();
    let requested: Vec<_> = rendered
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let name = line.strip_prefix('"')?.split('"').next()?;
            line.ends_with("\"1\"").then_some(name)
        })
        .collect();

    assert_eq!(requested, EXPECTED_BLOCKS);
    assert!(!rendered.contains("\"allplayers\""));
}

#[test]
fn the_fifteen_block_real_fixture_is_live_redacted_and_contains_required_events() {
    let fixture_text = include_str!("captured/in-progress-fifteen.json");
    let fixture: Value = serde_json::from_str(fixture_text).unwrap();
    let expected = [
        "provider",
        "map",
        "player",
        "hero",
        "abilities",
        "items",
        "buildings",
        "draft",
        "wearables",
        "events",
        "minimap",
        "roshan",
        "couriers",
        "neutralitems",
        "league",
    ];

    for block in expected {
        assert!(fixture.get(block).is_some(), "missing {block} block");
    }
    assert_eq!(
        fixture["map"]["game_state"],
        "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"
    );
    assert_eq!(fixture["hero"]["alive"], true);
    assert!(!fixture["minimap"].as_object().unwrap().is_empty());
    let events = fixture["events"].as_array().unwrap();
    assert!(events.iter().any(|event| {
        event["event_type"] == "generic_event"
            && event["data"]
                .as_str()
                .is_some_and(|data| data.contains("CHAT_MESSAGE_HERO_KILL"))
    }));
    assert!(events
        .iter()
        .any(|event| event["event_type"] == "chat_message"));

    for path in [
        &fixture["player"]["name"],
        &fixture["player"]["accountid"],
        &fixture["player"]["steamid"],
        &fixture["map"]["matchid"],
        &fixture["league"]["match_id"],
    ] {
        assert_eq!(path, "<redacted>");
    }
    assert_eq!(
        events
            .iter()
            .find(|event| event["event_type"] == "chat_message")
            .unwrap()["message"],
        "<redacted>"
    );

    let mut digit_run = 0;
    for byte in fixture_text.bytes().chain(std::iter::once(b' ')) {
        if byte.is_ascii_digit() {
            digit_run += 1;
        } else {
            assert_ne!(digit_run, 17, "fixture contains a SteamID-like number");
            digit_run = 0;
        }
    }
}

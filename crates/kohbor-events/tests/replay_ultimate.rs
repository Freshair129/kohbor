//! The replay tool feeds the own hero's abilities to the detector, as the live intake does.
//! The payloads are synthetic and shaped like the 2026-12-01 capture (cooldown and mana change
//! in the same payload when the ultimate is cast); they are not captured game data.

use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_CORPUS: AtomicU64 = AtomicU64::new(0);

struct Corpus(PathBuf);

impl Corpus {
    fn new(records: &[(u64, Value)]) -> Self {
        let id = NEXT_CORPUS.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("kohbor-replay-ult-{}-{id}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let corpus = dir.join("capture.jsonl");
        let contents = records
            .iter()
            .map(|(t_ms, body)| json!({"t_ms": t_ms, "gap_ms": 0, "body": body}).to_string())
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(&corpus, contents + "\n").unwrap();
        Self(corpus)
    }
}

impl Drop for Corpus {
    fn drop(&mut self) {
        if let Some(parent) = self.0.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }
}

fn payload(cooldown: i64, mana: i64, with_abilities: bool) -> Value {
    let mut body = json!({
        "provider": {"appid": 570},
        "map": {
            "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS",
            "customgamename": "",
            "matchid": "8000000001",
            "radiant_score": 5,
            "dire_score": 5
        },
        "player": {
            "activity": "playing",
            "steamid": "<STEAMID>",
            "team_name": "radiant",
            "kills": 0,
            "kill_streak": 0
        },
        "hero": {
            "name": "npc_dota_hero_pudge",
            "level": 12,
            "health": 800,
            "max_health": 1000,
            "mana": mana,
            "mana_percent": 50,
            "alive": true,
            "respawn_seconds": 0
        }
    });
    if with_abilities {
        body["abilities"] = json!({
            "ability0": {"name": "pudge_meat_hook", "level": 4, "can_cast": true, "passive": false,
                         "ability_active": true, "cooldown": 0, "max_cooldown": 0, "ultimate": false},
            "ability3": {"name": "pudge_dismember", "level": 1, "can_cast": cooldown == 0,
                         "passive": false, "ability_active": true, "cooldown": cooldown,
                         "max_cooldown": 30, "ultimate": true}
        });
    }
    body
}

fn replay(records: &[(u64, Value)]) -> String {
    let corpus = Corpus::new(records);
    let output = Command::new(env!("CARGO_BIN_EXE_kohbor-replay"))
        .arg(&corpus.0)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn a_cooldown_that_starts_with_the_cast_replays_as_ultimate_fired() {
    let text = replay(&[
        (0, payload(0, 300, true)),
        (1_000, payload(0, 300, true)),
        (2_000, payload(30, 200, true)),
        (3_000, payload(30, 201, true)),
    ]);
    assert!(text.contains("ultimate_fired=1"), "{text}");
}

#[test]
fn payloads_without_the_abilities_block_never_replay_an_ultimate() {
    let text = replay(&[
        (0, payload(0, 300, false)),
        (1_000, payload(0, 300, false)),
        (2_000, payload(30, 200, false)),
    ]);
    assert!(text.contains("ultimate_fired=0"), "{text}");
}

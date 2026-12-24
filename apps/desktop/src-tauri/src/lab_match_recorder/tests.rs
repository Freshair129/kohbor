//! All payloads here are synthetic. Nothing reads a real install, app data directory or log.

use super::config;
use super::dota_build::{self, DotaBuild};
use super::recorder::{Limits, Recorder, RunIdentity, Settings, FOOTER_RESERVE, IDLE_MS};
use super::redact::redact;
use super::service::{self, Message, Sink};
use flate2::read::GzDecoder;
use kohbor_gsi::admission::admit;
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

const STEAM_ID: &str = "76561198000000001";
const TOKEN: &str = "synthetic-token";

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "kohbor-match-recorder-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn settings(limits: Limits) -> Settings {
    Settings {
        kohbor_build: Arc::new(
            || json!({"app_version": "0.0.0-test", "git_sha_short": "abcdef123", "git_dirty": true}),
        ),
        dota_build: Arc::new(|| DotaBuild {
            state: "read",
            client_version: Some(7001),
            server_version: Some(7002),
            source_revision: Some(7003),
            version_date: Some("Jan 01 2026".to_owned()),
            version_time: Some("00:00:00".to_owned()),
            steam_build_id: Some(7004),
        }),
        ui_run_id: Arc::new(|| Some("20260101T000000Z-uie-nosha-00000".to_owned())),
        identity: Arc::new(RunIdentity::default()),
        limits,
    }
}

fn recorder(root: &Path) -> Recorder {
    Recorder::new(
        root.to_path_buf(),
        settings(Limits::default()),
        Arc::default(),
    )
}

fn body(game_state: &str, match_id: Option<&str>) -> Value {
    let mut body = json!({
        "auth": {"token": TOKEN},
        "provider": {"appid": 570, "version": 1},
        "map": {"game_state": game_state, "customgamename": "", "clock_time": 12},
        "player": {"activity": "playing", "steamid": STEAM_ID, "accountid": "39734273",
                   "name": "Synthetic Person", "team_name": "radiant", "kills": 1},
        "hero": {"name": "npc_dota_hero_axe"}
    });
    if let Some(id) = match_id {
        body["map"]["matchid"] = json!(id);
    }
    body
}

const LIVE: &str = "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS";

fn sink(capacity: usize) -> (Sink, Receiver<Message>, Arc<AtomicU64>) {
    let (tx, rx) = mpsc::sync_channel(capacity);
    let drops = Arc::new(AtomicU64::new(0));
    let clock = Arc::new(AtomicU64::new(0));
    let sink = Sink::new(
        tx,
        Arc::clone(&drops),
        Arc::new(move || {
            let step = clock.fetch_add(100, Ordering::Relaxed);
            (1_767_225_600_000 + step, 5_000 + step)
        }),
    );
    (sink, rx, drops)
}

fn offer(sink: &Sink, body: &Value) {
    sink.offer(body, &admit(body, TOKEN, None, None));
}

fn drain(recorder: &mut Recorder, rx: &Receiver<Message>) {
    while let Ok(message) = rx.try_recv() {
        recorder.handle(message);
    }
}

fn captures(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(root.join("matches"))
        .map(|entries| entries.map(|entry| entry.unwrap().path()).collect())
        .unwrap_or_default();
    found.sort();
    found
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// The decompressed recording and whether the gzip stream was closed properly.
fn unpacked(capture: &Path) -> (String, bool) {
    let file = fs::File::open(capture.join("gsi.jsonl.gz")).unwrap();
    let mut bytes = Vec::new();
    let complete = GzDecoder::new(file).read_to_end(&mut bytes).is_ok();
    (String::from_utf8(bytes).unwrap(), complete)
}

fn parsed(text: &str) -> Vec<Value> {
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn lines(capture: &Path) -> Vec<Value> {
    let (text, complete) = unpacked(capture);
    assert!(complete, "a stopped recording is a complete gzip stream");
    parsed(&text)
}

/// A payload whose extra text barely compresses, so size caps are reached.
fn noisy(seed: u64, match_id: &str) -> Value {
    const ALPHABET: &[u8; 64] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_";
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let text: String = (0..600)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ALPHABET[(state >> 58) as usize] as char
        })
        .collect();
    let mut body = body(LIVE, Some(match_id));
    body["map"]["noise"] = json!(text);
    body
}

#[test]
fn redaction_removes_identifiers_everywhere_and_keeps_game_names_and_match_ids() {
    let mut payload = json!({
        "auth": {"token": "secret-token"},
        "previously": {
            "player": {"name": "Old Person", "steamid": STEAM_ID},
            "hero": {"name": "npc_dota_hero_lina"},
            "wearables": {"wearable0": 36060}
        },
        "added": {"player": {"name": true, "accountid": true}},
        "player": {
            "name": "Own Person", "accountid": "39734273", "kills": 3,
            "team2": {"player0": {"name": "Other Person", "pro_name": "Pro Person",
                                  "steamid": "76561198000000002"}}
        },
        "allplayers": {"76561198000000003": {"name": "Keyed Person"},
                       "7": {"name": "Listed Person", "hero": {"name": "npc_dota_hero_zuus"}}},
        "league": {"match_id": "9000000001",
                   "radiant": {"name": "Team", "players": [{"account_id": 5, "name": "League Person"}]}},
        "map": {"matchid": "9000000001"},
        "minimap": {"o0": {"name": "npc_dota_hero_luna"}, "o1": {"name": "Minimap Person"}},
        "hero": {"team2": {"player0": {"name": "npc_dota_hero_axe"}}},
        "items": {"team2": {"player0": {"slot0": {"name": "item_blink"}}}},
        "abilities": {"ability0": {"name": "axe_berserkers_call"}},
        "events": [{"event_type": "chat_message", "message": "private words", "player_id": 3}],
        "wearables": {"wearable0": 36060},
        "extra": {"token": "another-token", "text": "[76561198000000004]", "number": 76561198000000005_u64,
                  "list": ["76561198000000006"]}
    });
    redact(&mut payload);
    let text = payload.to_string();
    for raw in [
        "secret-token",
        "another-token",
        "private words",
        "Old Person",
        "Own Person",
        "Other Person",
        "Pro Person",
        "Keyed Person",
        "Listed Person",
        "League Person",
        "Minimap Person",
        "39734273",
        "36060",
        "765611980000000",
    ] {
        assert!(!text.contains(raw), "{raw} survived redaction");
    }
    for key in [
        "auth",
        "token",
        "steamid",
        "accountid",
        "account_id",
        "wearables",
        "message",
        "pro_name",
    ] {
        assert!(!text.contains(&format!("\"{key}\":")), "key {key} survived");
    }
    assert_eq!(payload["map"]["matchid"], "9000000001");
    assert_eq!(payload["league"]["match_id"], "9000000001");
    assert_eq!(payload["player"]["kills"], 3);
    assert_eq!(payload["events"][0]["player_id"], 3);
    assert_eq!(payload["minimap"]["o0"]["name"], "npc_dota_hero_luna");
    assert_eq!(
        payload["hero"]["team2"]["player0"]["name"],
        "npc_dota_hero_axe"
    );
    assert_eq!(payload["previously"]["hero"]["name"], "npc_dota_hero_lina");
    assert_eq!(
        payload["allplayers"]["7"]["hero"]["name"],
        "npc_dota_hero_zuus"
    );
    assert_eq!(
        payload["items"]["team2"]["player0"]["slot0"]["name"],
        "item_blink"
    );
    assert_eq!(
        payload["abilities"]["ability0"]["name"],
        "axe_berserkers_call"
    );
    assert_eq!(payload["league"]["radiant"]["name"], "Team");
}

#[test]
fn the_gate_off_creates_nothing_and_starts_nothing() {
    for (lab_env, switch) in [(false, Some(true)), (true, None), (true, Some(false))] {
        let data = TempDir::new();
        if let Some(enabled) = switch {
            config::save(&data.0, enabled).unwrap();
        }
        let before = fs::read_dir(&data.0).unwrap().count();
        let started = service::start_if_enabled(
            &data.0,
            lab_env,
            settings(Limits::default()),
            Arc::new(|| (1, 1)),
        );
        assert!(
            started.unwrap().is_none(),
            "lab_env={lab_env} switch={switch:?}"
        );
        assert!(!config::root(&data.0).exists());
        assert_eq!(fs::read_dir(&data.0).unwrap().count(), before);
    }
}

#[test]
fn the_switch_is_off_by_default_and_a_corrupt_file_keeps_it_off() {
    let data = TempDir::new();
    assert_eq!(
        config::load(&data.0),
        config::Load {
            enabled: false,
            problem: None
        }
    );
    config::save(&data.0, true).unwrap();
    assert!(data.0.join("lab").join("match-recorder.json").is_file());
    assert!(config::load(&data.0).enabled);
    fs::write(config::path(&data.0), b"{not json").unwrap();
    assert_eq!(
        config::load(&data.0),
        config::Load {
            enabled: false,
            problem: Some("config_invalid")
        }
    );
}

#[test]
fn a_recording_leaves_out_repeats_and_keeps_only_hero_and_lane_creep_marks() {
    let data = TempDir::new();
    let mut recorder = recorder(&data.0);
    let (sink, rx, _) = sink(8);
    let mut payload = body(LIVE, Some("9000000001"));
    payload["previously"] = json!({"map": {"clock_time": 11}});
    payload["added"] = json!({"minimap": {"o9": true}});
    payload["abilities"] = json!({"ability0": {"name": "axe_berserkers_call"}});
    payload["minimap"] = json!({
        "o0": {"unitname": "npc_dota_hero_axe", "xpos": 1, "ypos": 2},
        "o1": {"unitname": "npc_dota_creep_goodguys_melee", "xpos": 3, "ypos": 4},
        "o2": {"unitname": "npc_dota_observer_wards", "xpos": 5, "ypos": 6},
        "o3": {"name": "npc_dota_hero_zuus", "xpos": 7, "ypos": 8},
        "o4": {"image": "minimap_plaincircle", "xpos": 9, "ypos": 10},
        "o5": {"unitname": "npc_dota_badguys_siege", "xpos": 11, "ypos": 12},
        "o6": {"unitname": "npc_dota_neutral_kobold", "xpos": 13, "ypos": 14}
    });
    offer(&sink, &payload);
    let mut menu = body(LIVE, None);
    menu["player"] = json!({});
    offer(&sink, &menu);
    drain(&mut recorder, &rx);

    let capture = &captures(&data.0)[0];
    let written = lines(capture);
    let stored = &written[0]["body"];
    assert!(stored.get("previously").is_none(), "{stored}");
    assert!(stored.get("added").is_none(), "{stored}");
    let marks: Vec<&str> = stored["minimap"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(marks, ["o0", "o1", "o3", "o5"]);
    assert_eq!(stored["minimap"]["o1"]["ypos"], 4);
    assert_eq!(stored["minimap"]["o0"]["xpos"], 1);
    assert_eq!(
        stored["abilities"]["ability0"]["name"],
        "axe_berserkers_call"
    );
    assert_eq!(stored["map"]["clock_time"], 12);
    // A reader must be able to tell left out from unknown.
    assert_eq!(
        read_json(&capture.join("header.json"))["omitted"],
        json!(["previously", "added", "minimap_non_hero_non_lane_creep"])
    );
}

#[test]
fn a_game_writes_header_redacted_lines_and_footer() {
    let data = TempDir::new();
    let (sink, rx, _) = sink(16);
    let drops = Arc::default();
    let mut recorder = Recorder::new(data.0.clone(), settings(Limits::default()), drops);
    offer(
        &sink,
        &body("DOTA_GAMERULES_STATE_HERO_SELECTION", Some("9000000001")),
    );
    offer(&sink, &body(LIVE, Some("9000000001")));
    let mut menu = body(LIVE, None);
    menu["player"] = json!({});
    offer(&sink, &menu);
    drain(&mut recorder, &rx);

    let found = captures(&data.0);
    assert_eq!(found.len(), 1);
    let capture = &found[0];
    let capture_id = capture.file_name().unwrap().to_str().unwrap();
    let (run_id, number) = capture_id.rsplit_once('.').unwrap();
    assert_eq!(number, "m01");
    assert!(
        run_id.starts_with("20260101T000000Z-rec-abcdef123-dirty-"),
        "{run_id}"
    );
    assert_eq!(run_id.rsplit('-').next().unwrap().len(), 5);

    let header = read_json(&capture.join("header.json"));
    assert_eq!(header["schema"], "kohbor.match-recording");
    assert_eq!(header["schema_version"], 2);
    assert_eq!(header["capture_id"], capture_id);
    assert_eq!(header["run_id"], run_id);
    assert_eq!(header["ui_run_id"], "20260101T000000Z-uie-nosha-00000");
    assert_eq!(header["started_utc_ms"], 1_767_225_600_000_u64);
    assert_eq!(header["started_mono_ms"], 5_000);
    assert_eq!(header["kohbor_build"]["app_version"], "0.0.0-test");
    assert_eq!(header["dota_build"]["state"], "read");
    assert_eq!(header["dota_build"]["client_version"], 7001);
    assert_eq!(header["os_build"], Value::Null);

    let written = lines(capture);
    assert_eq!(written.len(), 2);
    for (seq, line) in written.iter().enumerate() {
        assert_eq!(line["seq"], seq);
        assert_eq!(line["ts_utc_ms"], 1_767_225_600_000_u64 + 100 * seq as u64);
        assert_eq!(line["mono_ms"], 5_000 + 100 * seq as u64);
        assert_eq!(line["body"]["map"]["matchid"], "9000000001");
        assert_eq!(line.as_object().unwrap().len(), 4);
    }
    assert!(!capture.join("gsi.jsonl").exists(), "no plain copy");
    let (raw, _) = unpacked(capture);
    for secret in [TOKEN, STEAM_ID, "Synthetic Person", "39734273"] {
        assert!(!raw.contains(secret));
    }

    let footer = read_json(&capture.join("footer.json"));
    assert_eq!(footer["stop_reason"], "game_left");
    assert_eq!(footer["ended_utc_ms"], 1_767_225_600_200_u64);
    assert_eq!(footer["packets_written"], 2);
    assert_eq!(footer["packets_dropped"], 0);
    assert_eq!(
        footer["dota_build_at_end"],
        json!({
            "client_version": 7001, "server_version": 7002, "source_revision": 7003, "steam_build_id": 7004
        })
    );
}

#[test]
fn a_new_match_id_and_a_return_from_post_game_each_start_a_new_recording() {
    let data = TempDir::new();
    let (sink, rx, _) = sink(16);
    let mut recorder = recorder(&data.0);
    offer(&sink, &body(LIVE, Some("9000000001")));
    offer(&sink, &body(LIVE, Some("9000000002")));
    offer(&sink, &body("DOTA_GAMERULES_STATE_POST_GAME", None));
    offer(&sink, &body("DOTA_GAMERULES_STATE_HERO_SELECTION", None));
    drain(&mut recorder, &rx);
    let found = captures(&data.0);
    assert_eq!(found.len(), 3);
    assert_eq!(
        read_json(&found[0].join("footer.json"))["stop_reason"],
        "match_changed"
    );
    assert_eq!(
        read_json(&found[1].join("footer.json"))["stop_reason"],
        "new_game"
    );
    assert_eq!(lines(&found[1]).len(), 2, "post game stays with its game");
    assert!(found[2].to_str().unwrap().ends_with(".m03"));
}

#[test]
fn spectating_ends_a_recording_but_an_unknown_game_state_does_not() {
    let data = TempDir::new();
    let (sink, rx, _) = sink(16);
    let mut recorder = recorder(&data.0);
    offer(&sink, &body(LIVE, Some("9000000001")));
    offer(
        &sink,
        &body("DOTA_GAMERULES_STATE_NOT_KNOWN", Some("9000000001")),
    );
    drain(&mut recorder, &rx);
    assert!(!captures(&data.0)[0].join("footer.json").exists());
    let mut spectating = body(LIVE, None);
    spectating["player"] = json!({"team2": {}});
    offer(&sink, &spectating);
    drain(&mut recorder, &rx);
    let footer = read_json(&captures(&data.0)[0].join("footer.json"));
    assert_eq!(footer["stop_reason"], "game_left");
    assert_eq!(footer["packets_written"], 1);
}

#[test]
fn silence_ends_a_recording_at_the_time_of_the_last_payload() {
    let data = TempDir::new();
    let (sink, rx, _) = sink(16);
    let mut recorder = recorder(&data.0);
    offer(&sink, &body(LIVE, Some("9000000001")));
    drain(&mut recorder, &rx);
    recorder.tick(5_000 + IDLE_MS - 1);
    assert!(!captures(&data.0)[0].join("footer.json").exists());
    recorder.tick(5_000 + IDLE_MS);
    let footer = read_json(&captures(&data.0)[0].join("footer.json"));
    assert_eq!(footer["stop_reason"], "source_silent");
    assert_eq!(footer["ended_utc_ms"], 1_767_225_600_000_u64);
}

#[test]
fn a_recording_that_never_stopped_has_no_footer() {
    let data = TempDir::new();
    let (sink, rx, _) = sink(16);
    let mut recorder = recorder(&data.0);
    offer(&sink, &body(LIVE, Some("9000000001")));
    drain(&mut recorder, &rx);
    let capture = &captures(&data.0)[0];
    // A crash leaves the stream open, yet every payload already written can be read.
    let (text, complete) = unpacked(capture);
    assert!(!complete);
    assert_eq!(parsed(&text).len(), 1);
    drop(recorder);
    assert!(capture.join("header.json").is_file());
    assert!(
        !capture.join("footer.json").exists(),
        "no footer means ended unknown"
    );
}

#[test]
fn a_full_queue_drops_without_blocking_and_the_footer_counts_it() {
    let data = TempDir::new();
    let (sink, rx, drops) = sink(1);
    let mut recorder = Recorder::new(
        data.0.clone(),
        settings(Limits::default()),
        Arc::clone(&drops),
    );
    for _ in 0..3 {
        offer(&sink, &body(LIVE, Some("9000000001")));
    }
    assert_eq!(drops.load(Ordering::Relaxed), 2);
    drain(&mut recorder, &rx);
    recorder.stop("app_exit", 1_767_225_700_000);
    let footer = read_json(&captures(&data.0)[0].join("footer.json"));
    assert_eq!(footer["packets_written"], 1);
    assert_eq!(footer["packets_dropped"], 2);
    assert_eq!(footer["stop_reason"], "app_exit");
    assert_eq!(recorder.snapshot().packets_dropped, 2);
}

fn folder_bytes(root: &Path) -> u64 {
    captures(root)
        .iter()
        .flat_map(|capture| fs::read_dir(capture).unwrap())
        // Not `DirEntry::metadata`: Windows reports a stale size there for a file still open.
        .map(|file| fs::metadata(file.unwrap().path()).unwrap().len())
        .sum()
}

#[test]
fn the_recording_cap_stops_writing_and_deletes_nothing() {
    let data = TempDir::new();
    let (sink, rx, _) = sink(64);
    let cap = FOOTER_RESERVE + 3_000;
    let limits = Limits {
        per_recording: cap,
        total: 1_000_000,
    };
    let mut recorder = Recorder::new(data.0.clone(), settings(limits), Arc::default());
    for seed in 0..20 {
        offer(&sink, &noisy(seed, "9000000001"));
    }
    drain(&mut recorder, &rx);
    let found = captures(&data.0);
    assert_eq!(
        found.len(),
        1,
        "a capped game does not start a second recording"
    );
    let footer = read_json(&found[0].join("footer.json"));
    assert_eq!(footer["stop_reason"], "size_limit");
    let written = lines(&found[0]).len();
    assert!(written > 0 && written < 20);
    assert_eq!(footer["packets_written"], written);
    assert!(folder_bytes(&data.0) <= cap);
    assert_eq!(recorder.snapshot().blocked, Some("size_limit"));

    offer(&sink, &body(LIVE, Some("9000000002")));
    drain(&mut recorder, &rx);
    assert_eq!(captures(&data.0).len(), 2, "the next game records again");
    assert_eq!(recorder.snapshot().blocked, None);
}

#[test]
fn the_total_cap_stops_writing_and_refuses_new_recordings() {
    let data = TempDir::new();
    let old = data.0.join("matches").join("older");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("gsi.jsonl"), vec![b'x'; 2_000]).unwrap();
    let cap = 2_000 + FOOTER_RESERVE + 2_400;
    let limits = Limits {
        per_recording: 1_000_000,
        total: cap,
    };
    let (sink, rx, _) = sink(64);
    let mut recorder = Recorder::new(data.0.clone(), settings(limits), Arc::default());
    for seed in 0..20 {
        offer(&sink, &noisy(seed, "9000000001"));
    }
    drain(&mut recorder, &rx);
    assert!(folder_bytes(&data.0) <= cap);
    let found = captures(&data.0);
    assert_eq!(found.len(), 2);
    let new = found.iter().find(|path| !path.ends_with("older")).unwrap();
    assert_eq!(
        read_json(&new.join("footer.json"))["stop_reason"],
        "total_size_limit"
    );
    assert_eq!(fs::read(old.join("gsi.jsonl")).unwrap().len(), 2_000);
    assert!(recorder.snapshot().cap_reached);

    let full = Limits {
        per_recording: 1_000_000,
        total: 2_000,
    };
    let mut refused = Recorder::new(data.0.clone(), settings(full), Arc::default());
    offer(&sink, &body(LIVE, Some("9000000003")));
    drain(&mut refused, &rx);
    assert_eq!(captures(&data.0).len(), 2);
    assert_eq!(refused.snapshot().blocked, Some("total_size_limit"));
}

#[test]
fn the_cap_counts_the_compressed_bytes_on_disk() {
    let data = TempDir::new();
    let (sink, rx, _) = sink(64);
    // Forty alike payloads are far over this cap as plain text and far under it compressed.
    let cap = FOOTER_RESERVE + 4_000;
    let limits = Limits {
        per_recording: cap,
        total: 1_000_000,
    };
    let mut recorder = Recorder::new(data.0.clone(), settings(limits), Arc::default());
    for _ in 0..40 {
        offer(&sink, &body(LIVE, Some("9000000001")));
    }
    drain(&mut recorder, &rx);
    let snapshot = recorder.snapshot();
    assert_eq!(snapshot.blocked, None);
    assert_eq!(snapshot.total_bytes, Some(folder_bytes(&data.0)));
    assert_eq!(snapshot.recording.unwrap().bytes, folder_bytes(&data.0));
    let capture = &captures(&data.0)[0];
    let (text, _) = unpacked(capture);
    assert_eq!(parsed(&text).len(), 40);
    assert!(text.len() as u64 > cap);
}

#[test]
fn the_production_limits_are_the_approved_ones() {
    let limits = Limits::default();
    assert_eq!(limits.per_recording, 500_000_000);
    assert_eq!(limits.total, 2_000_000_000);
}

#[test]
fn the_dota_build_is_read_fresh_and_takes_only_the_buildid_line() {
    let library = TempDir::new();
    let steamapps = library.0.join("steamapps");
    let game = steamapps.join("common").join("dota 2 beta");
    fs::create_dir_all(game.join("game/dota")).unwrap();
    fs::write(
        game.join("game/dota/steam.inf"),
        "ClientVersion=6955\r\nServerVersion=6956\r\nProductName=dota2\r\n\
         SourceRevision=9000123\r\nVersionDate=Jun 30 2026\r\nVersionTime=12:34:56\r\n",
    )
    .unwrap();
    fs::write(
        steamapps.join("appmanifest_570.acf"),
        "\"AppState\"\n{\n\t\"appid\"\t\t\"570\"\n\t\"TargetBuildID\"\t\t\"1\"\n\
         \t\"buildid\"\t\t\"19000111\"\n\t\"LastOwner\"\t\t\"76561198000000001\"\n}\n",
    )
    .unwrap();
    let read = dota_build::read(Some(&game));
    assert_eq!(
        serde_json::to_value(&read).unwrap(),
        json!({"state": "read", "client_version": 6955, "server_version": 6956,
               "source_revision": 9000123, "version_date": "Jun 30 2026",
               "version_time": "12:34:56", "steam_build_id": 19000111})
    );
    fs::write(game.join("game/dota/steam.inf"), "ClientVersion=7047\n").unwrap();
    let second = dota_build::read(Some(&game));
    assert_eq!(second.client_version, Some(7047), "no cached value");
    assert_eq!(
        second.state, "unavailable",
        "server version and revision are missing"
    );
    assert_eq!(second.server_version, None);

    for missing in [dota_build::read(None), dota_build::read(Some(&library.0))] {
        assert_eq!(missing.state, "unavailable");
        assert_eq!(missing.client_version, None);
        assert_eq!(missing.steam_build_id, None);
    }
}

#[test]
fn the_worker_records_and_writes_the_footer_when_stopped() {
    let data = TempDir::new();
    config::save(&data.0, true).unwrap();
    let service = service::start_if_enabled(
        &data.0,
        true,
        settings(Limits::default()),
        Arc::new(|| (1_767_225_600_000, 5_000)),
    )
    .unwrap()
    .expect("enabled");
    offer(&service.sink(), &body(LIVE, Some("9000000001")));
    assert!(service.stop("recorder_disabled", 1_767_225_700_000));
    let capture = &captures(&config::root(&data.0))[0];
    assert_eq!(lines(capture).len(), 1);
    assert_eq!(
        read_json(&capture.join("footer.json"))["stop_reason"],
        "recorder_disabled"
    );
}

//! Read-only snapshot of neutral and lane creep game data from the local install.

use kohbor_game_assets::keyvalues::{self, KvObject, KvValue};
use kohbor_game_assets::{Entry, Vpk};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

const MAX_ABILITY_SCRIPT_COUNT: usize = 512;
const MAX_ABILITY_SCRIPT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ABILITY_SCRIPTS_TOTAL_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct GameDataSnapshot {
    pub(crate) available: bool,
    pub(crate) reason: Option<String>,
    pub(crate) game_build: Option<u32>,
    pub(crate) sources: Vec<SourceHash>,
    pub(crate) units: BTreeMap<String, UnitData>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct SourceHash {
    pub(crate) path: String,
    pub(crate) sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(crate) struct UnitData {
    pub(crate) name_th: Option<String>,
    pub(crate) name_en: Option<String>,
    pub(crate) level: Option<u32>,
    pub(crate) hp: Option<f64>,
    pub(crate) mana: Option<f64>,
    pub(crate) armor: Option<f64>,
    pub(crate) magic_resist: Option<f64>,
    pub(crate) damage_min: Option<f64>,
    pub(crate) damage_max: Option<f64>,
    pub(crate) attack_rate: Option<f64>,
    pub(crate) attack_range: Option<f64>,
    pub(crate) move_speed: Option<f64>,
    pub(crate) vision_day: Option<f64>,
    pub(crate) vision_night: Option<f64>,
    pub(crate) bounty_gold_min: Option<f64>,
    pub(crate) bounty_gold_max: Option<f64>,
    pub(crate) bounty_xp: Option<f64>,
    pub(crate) abilities: Vec<AbilityData>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct AbilityData {
    pub(crate) id: String,
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) notes: Vec<String>,
    pub(crate) values: Vec<AbilityValue>,
    pub(crate) text_locale: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct AbilityValue {
    pub(crate) key: String,
    pub(crate) label: Option<String>,
    pub(crate) per_level: Vec<f64>,
}

#[derive(Clone, Debug, Default)]
struct AbilityDefinitions(BTreeMap<String, KvObject>);

#[derive(Clone, Debug, Default)]
struct Localization {
    tokens: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct LocalizedText {
    text: Option<String>,
    locale: Option<String>,
}

impl Localization {
    fn from_tokens(tokens: BTreeMap<String, String>) -> Self {
        Self {
            tokens: tokens
                .into_iter()
                .map(|(key, value)| (key.to_ascii_lowercase(), value))
                .collect(),
        }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.tokens
            .get(&key.to_ascii_lowercase())
            .map(String::as_str)
    }

    fn from_kv(text: &str) -> Option<Self> {
        let root = keyvalues::parse(text).ok()?;
        let lang = root.object("lang").unwrap_or(&root);
        let tokens = lang.object("Tokens").unwrap_or(lang);
        let mut values = BTreeMap::new();
        for (key, value) in tokens.entries() {
            if let KvValue::Scalar(value) = value {
                values.insert(key.clone(), value.clone());
            }
        }
        Some(Self::from_tokens(values))
    }
}

impl LocalizedText {
    fn select(
        token: &str,
        thai: &Localization,
        english: &Localization,
        values: &BTreeMap<String, String>,
    ) -> Self {
        if let Some(text) = thai.get(token) {
            return Self {
                text: Some(substitute_tokens(text, values)),
                locale: Some("th".to_owned()),
            };
        }
        if let Some(text) = english.get(token) {
            return Self {
                text: Some(substitute_tokens(text, values)),
                locale: Some("en".to_owned()),
            };
        }
        Self::default()
    }
}

static SNAPSHOT_CACHE: OnceLock<Mutex<BTreeMap<u32, GameDataSnapshot>>> = OnceLock::new();

/// Read the install in a blocking worker and return only the requested IDs.
#[tauri::command(rename_all = "snake_case")]
pub(crate) async fn game_data_snapshot(unit_ids: Vec<String>) -> GameDataSnapshot {
    let game = crate::intake::locate_game().ok();
    tauri::async_runtime::spawn_blocking(move || build_snapshot(game.as_deref(), &unit_ids))
        .await
        .unwrap_or_else(|_| unavailable_snapshot("WORKER_FAILED"))
}

fn build_snapshot(game: Option<&Path>, unit_ids: &[String]) -> GameDataSnapshot {
    let Some(game) = game else {
        return unavailable_snapshot("INSTALL_UNAVAILABLE");
    };
    let mut sources = BTreeMap::new();
    let steam_inf_path = game.join("game/dota/steam.inf");
    let steam_inf = fs::read(&steam_inf_path).ok();
    let game_build = steam_inf
        .as_deref()
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .and_then(parse_client_version);
    if let Some(bytes) = steam_inf.as_deref() {
        record_source(&mut sources, "game/dota/steam.inf", bytes);
    }

    let Some(build) = game_build else {
        return GameDataSnapshot {
            available: false,
            reason: Some("BUILD_UNAVAILABLE".to_owned()),
            game_build: None,
            sources: sources.into_values().collect(),
            units: BTreeMap::new(),
        };
    };
    let cache = SNAPSHOT_CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Some(snapshot) = crate::intake::lock(cache).get(&build).cloned() {
        return requested_units(snapshot, unit_ids);
    }

    let vpk_path = game.join("game/dota/pak01_dir.vpk");
    let Ok(vpk) = Vpk::open(vpk_path) else {
        return GameDataSnapshot {
            available: false,
            reason: Some("VPK_UNREADABLE".to_owned()),
            game_build: Some(build),
            sources: sources.into_values().collect(),
            units: BTreeMap::new(),
        };
    };

    let Some(unit_text) = read_vpk_text(&vpk, "scripts/npc/npc_units.txt", &mut sources) else {
        return GameDataSnapshot {
            available: false,
            reason: Some("VPK_UNREADABLE".to_owned()),
            game_build: Some(build),
            sources: sources.into_values().collect(),
            units: BTreeMap::new(),
        };
    };
    let unit_root = match keyvalues::parse(&unit_text) {
        Ok(root) => root,
        Err(_) => {
            return GameDataSnapshot {
                available: false,
                reason: Some("VPK_UNREADABLE".to_owned()),
                game_build: Some(build),
                sources: sources.into_values().collect(),
                units: BTreeMap::new(),
            };
        }
    };

    let mut definitions = AbilityDefinitions::default();
    if let Some(text) = read_vpk_text(&vpk, "scripts/npc/npc_abilities.txt", &mut sources) {
        if let Ok(root) = keyvalues::parse(&text) {
            collect_ability_definitions(&root, &mut definitions);
        }
    }
    load_ability_includes(&vpk, &mut definitions, &mut sources);

    let mut thai = Localization::default();
    let mut english = Localization::default();
    for (path, locale) in [
        ("resource/localization/abilities_thai.txt", "th"),
        ("resource/localization/dota_thai.txt", "th"),
        ("resource/localization/abilities_english.txt", "en"),
        ("resource/localization/dota_english.txt", "en"),
    ] {
        if let Some(text) = read_vpk_text(&vpk, path, &mut sources) {
            if let Some(parsed) = Localization::from_kv(&text) {
                if locale == "th" {
                    thai.merge(parsed);
                } else {
                    english.merge(parsed);
                }
            }
        }
    }

    let root = unit_root.object("DOTAUnits").unwrap_or(&unit_root);
    let mut all_units = BTreeMap::new();
    for (id, value) in root.entries() {
        let KvValue::Object(unit) = value else {
            continue;
        };
        if !valid_game_data_id(id) {
            continue;
        }
        all_units.insert(
            id.clone(),
            unit_from_kv(id, unit, &definitions, &thai, &english),
        );
    }

    let full_snapshot = GameDataSnapshot {
        available: true,
        reason: None,
        game_build: Some(build),
        sources: sources.into_values().collect(),
        units: all_units,
    };
    {
        let mut cache = crate::intake::lock(cache);
        if cache.len() >= 4 {
            if let Some(oldest_build) = cache.keys().next().copied() {
                cache.remove(&oldest_build);
            }
        }
        cache.insert(build, full_snapshot.clone());
    }
    requested_units(full_snapshot, unit_ids)
}

fn requested_units(mut snapshot: GameDataSnapshot, unit_ids: &[String]) -> GameDataSnapshot {
    let requested = unit_ids
        .iter()
        .filter(|id| valid_game_data_id(id))
        .map(|id| id.as_str())
        .collect::<BTreeSet<_>>();
    snapshot
        .units
        .retain(|id, _| requested.contains(id.as_str()));
    snapshot
}

fn unavailable_snapshot(reason: &str) -> GameDataSnapshot {
    GameDataSnapshot {
        available: false,
        reason: Some(reason.to_owned()),
        game_build: None,
        sources: Vec::new(),
        units: BTreeMap::new(),
    }
}

fn read_vpk_text(
    vpk: &Vpk,
    path: &str,
    sources: &mut BTreeMap<String, SourceHash>,
) -> Option<String> {
    let entry = vpk.find(path)?;
    let bytes = vpk.read(&entry).ok()?;
    record_source(sources, path, &bytes);
    String::from_utf8(bytes).ok()
}

fn read_entry_text(
    vpk: &Vpk,
    entry: &Entry,
    sources: &mut BTreeMap<String, SourceHash>,
) -> Option<String> {
    let bytes = vpk.read(entry).ok()?;
    record_source(sources, entry.path(), &bytes);
    String::from_utf8(bytes).ok()
}

fn record_source(sources: &mut BTreeMap<String, SourceHash>, path: &str, bytes: &[u8]) {
    let mut hash = Sha256::new();
    hash.update(bytes);
    let mut hex = String::with_capacity(64);
    for byte in hash.finalize() {
        let _ = write!(hex, "{byte:02x}");
    }
    sources.insert(
        path.to_owned(),
        SourceHash {
            path: path.to_owned(),
            sha256: hex,
        },
    );
}

fn load_ability_includes(
    vpk: &Vpk,
    definitions: &mut AbilityDefinitions,
    sources: &mut BTreeMap<String, SourceHash>,
) {
    let Ok(entries) = vpk.list_prefix("scripts/npc/abilities", "txt") else {
        return;
    };
    let mut total_bytes = 0_u64;
    for entry in entries.into_iter().take(MAX_ABILITY_SCRIPT_COUNT) {
        let size = entry.encoded_len();
        if size > MAX_ABILITY_SCRIPT_BYTES
            || total_bytes.saturating_add(size) > MAX_ABILITY_SCRIPTS_TOTAL_BYTES
        {
            continue;
        }
        total_bytes = total_bytes.saturating_add(size);
        let Some(text) = read_entry_text(vpk, &entry, sources) else {
            continue;
        };
        if let Ok(root) = keyvalues::parse(&text) {
            collect_ability_definitions(&root, definitions);
        }
    }
}

fn collect_ability_definitions(root: &KvObject, definitions: &mut AbilityDefinitions) {
    let root = root.object("DOTAAbilities").unwrap_or(root);
    for (id, value) in root.entries() {
        if let KvValue::Object(object) = value {
            definitions
                .0
                .insert(id.to_ascii_lowercase(), object.clone());
        }
    }
}

fn unit_from_kv(
    id: &str,
    unit: &KvObject,
    definitions: &AbilityDefinitions,
    thai: &Localization,
    english: &Localization,
) -> UnitData {
    let name_token = unit.scalar("Name").unwrap_or(id);
    let name_keys = [
        name_token.to_owned(),
        format!("DOTA_Tooltip_Unit_{id}"),
        id.to_owned(),
    ];
    let name_th = first_localized(&name_keys, thai);
    let name_en = first_localized(&name_keys, english);
    let mut abilities = Vec::new();
    for index in 1..=32 {
        let key = format!("Ability{index}");
        let Some(ability_id) = unit
            .scalar(&key)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        abilities.push(ability_data(ability_id, definitions, thai, english));
    }
    UnitData {
        name_th,
        name_en,
        level: unit.scalar("Level").and_then(parse_u32),
        hp: unit.scalar("StatusHealth").and_then(parse_number),
        mana: unit.scalar("StatusMana").and_then(parse_number),
        armor: unit.scalar("ArmorPhysical").and_then(parse_number),
        magic_resist: unit.scalar("MagicalResistance").and_then(parse_number),
        damage_min: unit.scalar("AttackDamageMin").and_then(parse_number),
        damage_max: unit.scalar("AttackDamageMax").and_then(parse_number),
        attack_rate: unit.scalar("AttackRate").and_then(parse_number),
        attack_range: unit.scalar("AttackRange").and_then(parse_number),
        move_speed: unit.scalar("MovementSpeed").and_then(parse_number),
        vision_day: unit.scalar("VisionDaytimeRange").and_then(parse_number),
        vision_night: unit.scalar("VisionNighttimeRange").and_then(parse_number),
        bounty_gold_min: unit.scalar("BountyGoldMin").and_then(parse_number),
        bounty_gold_max: unit.scalar("BountyGoldMax").and_then(parse_number),
        bounty_xp: unit.scalar("BountyXP").and_then(parse_number),
        abilities,
    }
}

fn ability_data(
    id: &str,
    definitions: &AbilityDefinitions,
    thai: &Localization,
    english: &Localization,
) -> AbilityData {
    let ability = definitions.0.get(&id.to_ascii_lowercase());
    let parsed_values = ability_values(ability);
    let value_text = parsed_values
        .iter()
        .map(|value| {
            (
                value.key.clone(),
                value
                    .per_level
                    .iter()
                    .map(|number| format_number(*number))
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let prefix = format!("DOTA_Tooltip_ability_{id}");
    let name = LocalizedText::select(&prefix, thai, english, &value_text);
    let description =
        LocalizedText::select(&format!("{prefix}_Description"), thai, english, &value_text);
    let mut notes = Vec::new();
    let mut note_locales = Vec::new();
    for index in 0..16 {
        let note =
            LocalizedText::select(&format!("{prefix}_Note{index}"), thai, english, &value_text);
        if let Some(text) = note.text {
            notes.push(text);
            note_locales.push(note.locale);
        }
    }
    let values = parsed_values
        .into_iter()
        .map(|mut value| {
            value.label = LocalizedText::select(
                &format!("{prefix}_{}", value.key),
                thai,
                english,
                &value_text,
            )
            .text;
            value
        })
        .collect();
    let locales = std::iter::once(name.locale)
        .chain(std::iter::once(description.locale))
        .chain(note_locales)
        .flatten()
        .collect::<Vec<_>>();
    let text_locale = if locales.iter().any(|locale| locale == "en") {
        Some("en".to_owned())
    } else if locales.iter().any(|locale| locale == "th") {
        Some("th".to_owned())
    } else {
        None
    };
    AbilityData {
        id: id.to_owned(),
        name: name.text,
        description: description.text,
        notes,
        values,
        text_locale,
    }
}

fn ability_values(ability: Option<&KvObject>) -> Vec<AbilityValue> {
    let Some(ability) = ability else {
        return Vec::new();
    };
    let mut values = BTreeMap::<String, Vec<f64>>::new();
    if let Some(fields) = ability.object("AbilityValues") {
        for (key, value) in fields.entries() {
            let raw = match value {
                KvValue::Scalar(value) => Some(value.as_str()),
                KvValue::Object(value) => value.scalar("value"),
            };
            if let Some(numbers) = raw.and_then(parse_number_list) {
                values.insert(key.clone(), numbers);
            }
        }
    }
    if let Some(specials) = ability.object("AbilitySpecial") {
        for (_, special) in specials.entries() {
            let KvValue::Object(fields) = special else {
                continue;
            };
            for (key, value) in fields.entries() {
                if key.eq_ignore_ascii_case("var_type")
                    || key.eq_ignore_ascii_case("LinkedSpecialBonus")
                {
                    continue;
                }
                let KvValue::Scalar(raw) = value else {
                    continue;
                };
                if let Some(numbers) = parse_number_list(raw) {
                    values.entry(key.clone()).or_insert(numbers);
                }
            }
        }
    }
    values
        .into_iter()
        .map(|(key, per_level)| AbilityValue {
            key,
            label: None,
            per_level,
        })
        .collect()
}

fn first_localized(keys: &[String], localization: &Localization) -> Option<String> {
    keys.iter().find_map(|key| {
        localization
            .get(key)
            .map(|value| substitute_tokens(value, &BTreeMap::new()))
    })
}

fn parse_number_list(raw: &str) -> Option<Vec<f64>> {
    let values = raw
        .split_ascii_whitespace()
        .map(|part| {
            part.trim_end_matches('%')
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
        })
        .collect::<Option<Vec<_>>>()?;
    (!values.is_empty()).then_some(values)
}

fn parse_number(raw: &str) -> Option<f64> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

fn parse_u32(raw: &str) -> Option<u32> {
    raw.trim().parse::<u32>().ok()
}

fn parse_client_version(steam_inf: &str) -> Option<u32> {
    steam_inf.lines().find_map(|line| {
        line.trim()
            .strip_prefix("ClientVersion=")?
            .parse::<u32>()
            .ok()
    })
}

/// Read only the installed Dota build from the same steam.inf source used by snapshots.
pub(crate) fn installed_game_build() -> Option<u32> {
    static BUILD: OnceLock<Option<u32>> = OnceLock::new();
    *BUILD.get_or_init(|| {
        let game = crate::intake::locate_game().ok()?;
        let bytes = fs::read(game.join("game/dota/steam.inf")).ok()?;
        parse_client_version(std::str::from_utf8(&bytes).ok()?)
    })
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        value.to_string()
    }
}

fn substitute_tokens(text: &str, values: &BTreeMap<String, String>) -> String {
    let mut output = String::with_capacity(text.len());
    let mut cursor = 0;
    while cursor < text.len() {
        let rest = &text[cursor..];
        let Some(character) = rest.chars().next() else {
            break;
        };
        if character == '<' {
            if let Some(end) = rest.find('>') {
                let tag = &rest[..=end];
                if tag[1..].trim_start().to_ascii_lowercase().starts_with("br") {
                    output.push('\n');
                }
                cursor += end + 1;
                continue;
            }
        }
        if character == '%' {
            if let Some(end) = rest[1..].find('%') {
                let key = &rest[1..=end];
                let replacement = values
                    .get(key)
                    .map(|value| {
                        value
                            .split_ascii_whitespace()
                            .collect::<Vec<_>>()
                            .join(" / ")
                    })
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "—".to_owned());
                output.push_str(&replacement);
                cursor += end + 2;
                continue;
            }
        }
        output.push(character);
        cursor += character.len_utf8();
    }
    output
}

fn valid_game_data_id(id: &str) -> bool {
    id.starts_with("npc_dota_")
        && id.len() <= 80
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

impl Localization {
    fn merge(&mut self, other: Self) {
        for (key, value) in other.tokens {
            self.tokens.entry(key).or_insert(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_snapshot, parse_client_version, substitute_tokens, unit_from_kv, AbilityDefinitions,
        Localization, LocalizedText,
    };
    use kohbor_game_assets::keyvalues;
    use std::collections::BTreeMap;

    #[test]
    fn snapshot_without_install_reports_unavailable() {
        let snapshot = build_snapshot(None, &[]);
        assert!(!snapshot.available);
        assert_eq!(snapshot.reason.as_deref(), Some("INSTALL_UNAVAILABLE"));
        assert!(snapshot.units.is_empty());
    }

    #[test]
    fn unit_fields_read_from_npc_units() {
        let root = keyvalues::parse(
            r#""DOTAUnits" {
                "npc_dota_neutral_test" {
                    "StatusHealth" "1100"
                    "BountyGoldMin" "49"
                    "Ability1" "x"
                }
            }"#,
        )
        .expect("synthetic npc_units fixture parses");
        let unit = root
            .object("DOTAUnits")
            .and_then(|units| units.object("npc_dota_neutral_test"))
            .expect("fixture unit exists");
        let parsed = unit_from_kv(
            "npc_dota_neutral_test",
            unit,
            &AbilityDefinitions::default(),
            &Localization::default(),
            &Localization::default(),
        );
        assert_eq!(parsed.hp, Some(1100.0));
        assert_eq!(parsed.bounty_gold_min, Some(49.0));
        assert_eq!(parsed.mana, None);
        assert_eq!(parsed.abilities.len(), 1);
        assert_eq!(parsed.abilities[0].id, "x");
    }

    #[test]
    fn ability_text_substitution_fallback_and_markup() {
        let values = BTreeMap::from([("armor".to_owned(), "2 3 4".to_owned())]);
        assert_eq!(
            substitute_tokens("ลด %armor% เกราะ", &values),
            "ลด 2 / 3 / 4 เกราะ"
        );
        assert_eq!(substitute_tokens("%missing%", &values), "—");
        assert_eq!(
            substitute_tokens("<font color='#fff'>A</font><br>B", &values),
            "A\nB"
        );

        let thai = Localization::from_tokens(BTreeMap::from([(
            "DOTA_Tooltip_ability_x".to_owned(),
            "ข้อความไทย".to_owned(),
        )]));
        let english = Localization::from_tokens(BTreeMap::from([(
            "DOTA_Tooltip_ability_x_Description".to_owned(),
            "English description".to_owned(),
        )]));
        let selected = LocalizedText::select(
            "DOTA_Tooltip_ability_x_Description",
            &thai,
            &english,
            &values,
        );
        assert_eq!(selected.text.as_deref(), Some("English description"));
        assert_eq!(selected.locale.as_deref(), Some("en"));
    }

    #[test]
    fn build_read_from_steam_inf() {
        assert_eq!(parse_client_version("ClientVersion=6997\n"), Some(6997));
    }

    #[test]
    fn snapshot_reads_a_synthetic_vpk_and_hashes_sources() {
        use std::fs;
        use std::path::{Path, PathBuf};
        use std::time::{SystemTime, UNIX_EPOCH};

        struct TempDir(PathBuf);
        impl TempDir {
            fn new() -> Self {
                static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let nonce = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("clock is after epoch")
                    .as_nanos();
                let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "kohbor-game-data-{}-{nonce}-{unique}",
                    std::process::id()
                ));
                fs::create_dir_all(&path).expect("create temporary install");
                Self(path)
            }
            fn path(&self) -> &Path {
                &self.0
            }
        }
        impl Drop for TempDir {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let temp = TempDir::new();
        let game = temp.path();
        fs::create_dir_all(game.join("game/dota")).expect("create synthetic install layout");
        fs::write(game.join("game/dota/steam.inf"), "ClientVersion=6997\n")
            .expect("write synthetic build file");
        let files = [
            (
                "scripts/npc/npc_units.txt",
                r#""DOTAUnits" { "npc_dota_neutral_test" { "StatusHealth" "1100" "BountyGoldMin" "49" "Ability1" "x" } }"#,
            ),
            (
                "scripts/npc/npc_abilities.txt",
                r#""DOTAAbilities" { "x" { "AbilityValues" { "armor" "2 3 4" } } }"#,
            ),
            (
                "resource/localization/abilities_thai.txt",
                r#""lang" { "Tokens" { "npc_dota_neutral_test" "Synthetic unit" "DOTA_Tooltip_ability_x" "Synthetic ability" } }"#,
            ),
        ];
        write_synthetic_vpk(&game.join("game/dota/pak01_dir.vpk"), &files);

        let snapshot = build_snapshot(Some(game), &["npc_dota_neutral_test".to_owned()]);
        assert!(snapshot.available);
        assert_eq!(snapshot.game_build, Some(6997));
        let unit = &snapshot.units["npc_dota_neutral_test"];
        assert_eq!(unit.hp, Some(1100.0));
        assert_eq!(unit.name_th.as_deref(), Some("Synthetic unit"));
        assert_eq!(unit.abilities[0].name.as_deref(), Some("Synthetic ability"));
        assert_eq!(unit.abilities[0].values[0].key, "armor");
        assert_eq!(unit.abilities[0].values[0].per_level, [2.0, 3.0, 4.0]);
        assert!(snapshot
            .sources
            .iter()
            .any(|source| source.path == "game/dota/steam.inf"));
        assert!(snapshot
            .sources
            .iter()
            .any(|source| source.path == "scripts/npc/npc_units.txt"));
        assert!(snapshot
            .sources
            .iter()
            .all(|source| source.sha256.len() == 64));
    }

    fn write_synthetic_vpk(path: &std::path::Path, files: &[(&str, &str)]) {
        use std::collections::BTreeMap;
        use std::fs;

        fn write_cstr(target: &mut Vec<u8>, value: &str) {
            target.extend_from_slice(value.as_bytes());
            target.push(0);
        }
        fn crc32(bytes: &[u8]) -> u32 {
            let mut crc = !0_u32;
            for byte in bytes {
                crc ^= u32::from(*byte);
                for _ in 0..8 {
                    let mask = 0_u32.wrapping_sub(crc & 1);
                    crc = (crc >> 1) ^ (0xedb8_8320 & mask);
                }
            }
            !crc
        }

        let mut grouped = BTreeMap::<(String, String), Vec<(String, Vec<u8>)>>::new();
        for (source_path, text) in files {
            let (directory, file) = source_path
                .rsplit_once('/')
                .expect("fixture path has directory");
            let (name, extension) = file.rsplit_once('.').expect("fixture path has extension");
            grouped
                .entry((extension.to_owned(), directory.to_owned()))
                .or_default()
                .push((name.to_owned(), text.as_bytes().to_vec()));
        }
        let mut tree = Vec::new();
        let mut payload = Vec::new();
        let mut current_extension = String::new();
        let mut extension_open = false;
        for ((extension, directory), entries) in grouped {
            if !extension_open || extension != current_extension {
                if extension_open {
                    write_cstr(&mut tree, "");
                }
                current_extension = extension;
                extension_open = true;
                write_cstr(&mut tree, &current_extension);
            }
            write_cstr(&mut tree, &directory);
            for (name, bytes) in entries {
                write_cstr(&mut tree, &name);
                tree.extend_from_slice(&crc32(&bytes).to_le_bytes());
                tree.extend_from_slice(&0_u16.to_le_bytes());
                tree.extend_from_slice(&0x7fff_u16.to_le_bytes());
                tree.extend_from_slice(&(payload.len() as u32).to_le_bytes());
                tree.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                tree.extend_from_slice(&0xffff_u16.to_le_bytes());
                payload.extend_from_slice(&bytes);
            }
            write_cstr(&mut tree, "");
        }
        if extension_open {
            write_cstr(&mut tree, "");
        }
        write_cstr(&mut tree, "");
        let mut vpk = vec![0_u8; 28];
        vpk[..4].copy_from_slice(&0x55aa_1234_u32.to_le_bytes());
        vpk[4..8].copy_from_slice(&2_u32.to_le_bytes());
        vpk[8..12].copy_from_slice(&(tree.len() as u32).to_le_bytes());
        vpk[12..16].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        vpk.extend_from_slice(&tree);
        vpk.extend_from_slice(&payload);
        fs::write(path, vpk).expect("write synthetic VPK fixture");
    }
}

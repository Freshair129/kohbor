//! Blink booster (DEC-BUILTIN-PACKS-20261130 item 3).
//!
//! When the player's own Blink Dagger (or an upgraded dagger) goes on cooldown in GSI, the app
//! plays the game's own blink sound again, louder, through the native audio engine. Off by
//! default. The sound is read at runtime from the installed game (read-only VPK access); no game
//! audio is stored in the repository or the app data directory.
//!
//! Edge detector rules (`BlinkDetector::observe`):
//! * Only verified own-hero data in the pre-game or live phase is observed; spectator, replay,
//!   custom-game and menu payloads carry no loadout and reset the detector.
//! * The first snapshot after a reset (start, reconnect, stale source gap, new or resumed
//!   session) only primes the detector: a cooldown already running then never fires.
//! * A dagger fires when the SAME dagger kind stays in the SAME inventory slot (slots 0-5) and
//!   its cooldown rises from at most `DAMAGE_LOCK_SECONDS` to above it. A slot move, a
//!   backpack swap, an item swap or an upgrade changes the slot or the kind and never fires;
//!   the 3 s damage lock never rises above the threshold; a refresher or a cooldown reset only
//!   lowers the cooldown.
//! * The hero must be alive in both snapshots (death and respawn snapshots never fire).
//! * At most one activation per `DEBOUNCE` window.

use crate::command_error::{CommandError, CommandResult};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use kohbor_gsi::admission::{Field, HeroFields, ItemSlot, OwnLoadout};
use serde::Serialize;
use serde_json::{json, Value};

/// Blink Dagger's damage lock shows as a short cooldown; a real use is 15 s before reductions.
pub(crate) const DAMAGE_LOCK_SECONDS: i64 = 3;
pub(crate) const DEBOUNCE: Duration = Duration::from_secs(2);
const PREFS_FILE: &str = "booster-prefs.json";
const PREFS_SCHEMA: u64 = 1;
pub(crate) const MAX_GAIN_DB: f32 = 12.0;
pub(crate) const DEFAULT_GAIN_DB: f32 = 6.0;
/// Recommended GSI values for the lowest delay (stated in the UI; never written silently).
pub(crate) const RECOMMENDED_THROTTLE: f32 = 0.1;
pub(crate) const RECOMMENDED_BUFFER: f32 = 0.0;
const QUEUE: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BlinkKind {
    Blink,
    Overwhelming,
    Swift,
    Arcane,
}

impl BlinkKind {
    pub(crate) fn from_item(name: &str) -> Option<Self> {
        match name {
            "item_blink" => Some(Self::Blink),
            "item_overwhelming_blink" => Some(Self::Overwhelming),
            "item_swift_blink" => Some(Self::Swift),
            "item_arcane_blink" => Some(Self::Arcane),
            _ => None,
        }
    }

    /// The game's own sound files (spike 2026-11-30). Upgraded daggers layer their own sound
    /// over the base blink in game; the booster plays the upgrade sound when it is readable,
    /// else the base blink.
    fn vpk_path(self) -> &'static str {
        match self {
            Self::Blink => "sounds/weapons/hero/antimage/blink_out.vsnd_c",
            Self::Overwhelming => "sounds/items/blink_overwhelming.vsnd_c",
            Self::Swift => "sounds/items/blink_swift.vsnd_c",
            Self::Arcane => "sounds/items/blink_arcane.vsnd_c",
        }
    }

    const ALL: [Self; 4] = [Self::Blink, Self::Overwhelming, Self::Swift, Self::Arcane];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BlinkItem {
    pub(crate) slot: u8,
    pub(crate) kind: BlinkKind,
    pub(crate) cooldown: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BlinkSnapshot {
    pub(crate) alive: Option<bool>,
    pub(crate) items: Vec<BlinkItem>,
}

/// Project one admitted own-hero payload; `None` when items are not readable.
pub(crate) fn snapshot_from(loadout: &OwnLoadout, hero: &HeroFields) -> Option<BlinkSnapshot> {
    let Field::Value(items) = &loadout.items else {
        return None;
    };
    let items = items
        .iter()
        .filter_map(|item| {
            let ItemSlot::Inventory(slot) = item.slot else {
                return None;
            };
            let name = item.name.value()?.as_deref()?;
            let kind = BlinkKind::from_item(name)?;
            let cooldown = *item.cooldown.value()?;
            Some(BlinkItem {
                slot,
                kind,
                cooldown,
            })
        })
        .collect();
    Some(BlinkSnapshot {
        alive: hero.alive.value().copied(),
        items,
    })
}

#[derive(Debug, Default)]
pub(crate) struct BlinkDetector {
    previous: Option<BlinkSnapshot>,
    last_fire: Option<Instant>,
}

impl BlinkDetector {
    pub(crate) fn reset(&mut self) {
        self.previous = None;
    }

    pub(crate) fn observe(
        &mut self,
        snapshot: Option<BlinkSnapshot>,
        now: Instant,
    ) -> Option<BlinkKind> {
        let Some(current) = snapshot else {
            self.reset();
            return None;
        };
        let previous = self.previous.replace(current.clone());
        let previous = previous?;
        if current.alive != Some(true) || previous.alive != Some(true) {
            return None;
        }
        let fired = current.items.iter().find(|item| {
            previous.items.iter().any(|before| {
                before.slot == item.slot
                    && before.kind == item.kind
                    && before.cooldown <= DAMAGE_LOCK_SECONDS
                    && item.cooldown > DAMAGE_LOCK_SECONDS
                    && item.cooldown > before.cooldown
            })
        })?;
        if self
            .last_fire
            .is_some_and(|last| now.saturating_duration_since(last) < DEBOUNCE)
        {
            return None;
        }
        self.last_fire = Some(now);
        Some(fired.kind)
    }
}

// ---------------------------------------------------------------------------------------------
// Preferences

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct BoosterPrefs {
    pub(crate) enabled: bool,
    pub(crate) gain_db: f32,
}

impl Default for BoosterPrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            gain_db: DEFAULT_GAIN_DB,
        }
    }
}

fn parse_prefs(bytes: &[u8]) -> BoosterPrefs {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return BoosterPrefs::default();
    };
    if value.get("schema_version").and_then(Value::as_u64) != Some(PREFS_SCHEMA) {
        return BoosterPrefs::default();
    }
    let enabled = value
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let gain_db = value
        .get("gain_db")
        .and_then(Value::as_f64)
        .filter(|gain| gain.is_finite())
        .map(|gain| (gain as f32).clamp(0.0, MAX_GAIN_DB))
        .unwrap_or(DEFAULT_GAIN_DB);
    BoosterPrefs { enabled, gain_db }
}

fn prefs_json(prefs: &BoosterPrefs) -> Value {
    json!({
        "schema_version": PREFS_SCHEMA,
        "enabled": prefs.enabled,
        "gain_db": prefs.gain_db,
        // Stub for a later player-chosen WAV; always null today.
        "custom_wav": Value::Null,
    })
}

// ---------------------------------------------------------------------------------------------
// Sound: the game's own files, converted to the engine format (mono 48 kHz i16)

pub(crate) type Mono48 = Arc<[i16]>;

#[derive(Clone)]
enum Sounds {
    NotLoaded,
    Loaded(HashMap<BlinkKind, Mono48>),
    Unavailable(&'static str),
}

/// Downmix to mono and resample linearly to 48 kHz.
pub(crate) fn to_mono_48k(pcm: &kohbor_game_assets::SoundPcm) -> Mono48 {
    let channels = usize::from(pcm.channels.max(1));
    let mono: Vec<f32> = pcm
        .samples
        .chunks_exact(channels)
        .map(|frame| frame.iter().map(|&s| f32::from(s)).sum::<f32>() / channels as f32)
        .collect();
    if mono.is_empty() {
        return Arc::from(Vec::new().into_boxed_slice());
    }
    let ratio = f64::from(pcm.sample_rate) / 48_000.0;
    let out_len = ((mono.len() as f64) / ratio).floor() as usize;
    let out: Vec<i16> = (0..out_len)
        .map(|index| {
            let position = index as f64 * ratio;
            let base = position.floor() as usize;
            let fraction = (position - base as f64) as f32;
            let a = mono[base.min(mono.len() - 1)];
            let b = mono[(base + 1).min(mono.len() - 1)];
            (a + (b - a) * fraction).round().clamp(-32_768.0, 32_767.0) as i16
        })
        .collect();
    Arc::from(out.into_boxed_slice())
}

/// Apply gain in dB with hard clipping at full scale.
pub(crate) fn apply_gain(pcm: &[i16], gain_db: f32) -> Mono48 {
    let factor = 10f32.powf(gain_db.clamp(0.0, MAX_GAIN_DB) / 20.0);
    let out: Vec<i16> = pcm
        .iter()
        .map(|&sample| {
            (f32::from(sample) * factor)
                .round()
                .clamp(-32_768.0, 32_767.0) as i16
        })
        .collect();
    Arc::from(out.into_boxed_slice())
}

fn load_from_game(game: Option<PathBuf>) -> Sounds {
    let Some(game) = game else {
        return Sounds::Unavailable("GAME_NOT_FOUND");
    };
    let Ok(vpk) = kohbor_game_assets::Vpk::open(game.join("game/dota/pak01_dir.vpk")) else {
        return Sounds::Unavailable("VPK_UNREADABLE");
    };
    let mut sounds = HashMap::new();
    for kind in BlinkKind::ALL {
        let Some(entry) = vpk.find(kind.vpk_path()) else {
            continue;
        };
        let Ok(bytes) = vpk.read(&entry) else {
            continue;
        };
        if let Ok(pcm) = kohbor_game_assets::decode_vsnd_c(&bytes) {
            sounds.insert(kind, to_mono_48k(&pcm));
        }
    }
    if !sounds.contains_key(&BlinkKind::Blink) {
        return Sounds::Unavailable("BLINK_SOUND_UNREADABLE");
    }
    Sounds::Loaded(sounds)
}

// ---------------------------------------------------------------------------------------------
// Service

pub(crate) type Player = Arc<dyn Fn(Mono48) -> Option<&'static str> + Send + Sync>;

struct Service {
    prefs_path: PathBuf,
    prefs: Mutex<BoosterPrefs>,
    sounds: Mutex<Sounds>,
    locate: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
    sender: SyncSender<BlinkKind>,
}

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();

impl Service {
    fn sounds(&self) -> Sounds {
        let mut sounds = crate::intake::lock(&self.sounds);
        if matches!(*sounds, Sounds::NotLoaded) {
            *sounds = load_from_game((self.locate)());
        }
        sounds.clone()
    }

    fn pcm_for(&self, kind: BlinkKind) -> Result<Mono48, &'static str> {
        match self.sounds() {
            Sounds::Loaded(map) => map
                .get(&kind)
                .or_else(|| map.get(&BlinkKind::Blink))
                .cloned()
                .ok_or("BLINK_SOUND_UNREADABLE"),
            Sounds::Unavailable(reason) => Err(reason),
            Sounds::NotLoaded => Err("BLINK_SOUND_UNREADABLE"),
        }
    }

    fn status(&self) -> Value {
        let prefs = *crate::intake::lock(&self.prefs);
        let (available, reason, kinds) = match self.sounds() {
            Sounds::Loaded(map) => {
                let mut kinds: Vec<_> = map.keys().copied().collect();
                kinds.sort_by_key(|kind| *kind as u8);
                (true, Value::Null, kinds)
            }
            Sounds::Unavailable(reason) => (false, json!(reason), Vec::new()),
            Sounds::NotLoaded => (false, json!("BLINK_SOUND_UNREADABLE"), Vec::new()),
        };
        json!({
            "schema_version": "1.0.0",
            "enabled": prefs.enabled,
            "gain_db": prefs.gain_db,
            "max_gain_db": MAX_GAIN_DB,
            "available": available,
            "reason": reason,
            "sounds": kinds,
            "custom_wav": Value::Null,
            "recommended_gsi": {"throttle": RECOMMENDED_THROTTLE, "buffer": RECOMMENDED_BUFFER},
        })
    }
}

/// Called by intake for each detected activation; never blocks.
pub(crate) fn offer(kind: BlinkKind) {
    if let Some(service) = SERVICE.get() {
        if crate::intake::lock(&service.prefs).enabled {
            let _ = service.sender.try_send(kind);
        }
    }
}

/// Start the booster worker once. `player` hands the PCM to the native engine.
pub(crate) fn start(data_dir: &Path, player: Player) {
    let prefs_path = data_dir.join(PREFS_FILE);
    let prefs = std::fs::read(&prefs_path)
        .map(|bytes| parse_prefs(&bytes))
        .unwrap_or_default();
    let (sender, receiver) = mpsc::sync_channel(QUEUE);
    let service = Arc::new(Service {
        prefs_path,
        prefs: Mutex::new(prefs),
        sounds: Mutex::new(Sounds::NotLoaded),
        locate: Box::new(|| crate::intake::locate_game().ok()),
        sender,
    });
    if SERVICE.set(service.clone()).is_err() {
        return;
    }
    if let Err(error) = thread::Builder::new()
        .name("blink-booster".into())
        .spawn(move || worker(service, receiver, player))
    {
        crate::log_warn!("audio", "booster_worker_unavailable", format!("{error}"));
    }
}

fn worker(service: Arc<Service>, receiver: Receiver<BlinkKind>, player: Player) {
    if crate::intake::lock(&service.prefs).enabled {
        let _ = service.sounds();
    }
    while let Ok(kind) = receiver.recv() {
        let prefs = *crate::intake::lock(&service.prefs);
        if !prefs.enabled {
            continue;
        }
        match service.pcm_for(kind) {
            Ok(pcm) => {
                let outcome = player(apply_gain(&pcm, prefs.gain_db)).unwrap_or("off");
                crate::log_debug!(
                    "audio",
                    "booster_played",
                    "blink booster cue",
                    outcome = outcome
                );
            }
            Err(reason) => {
                crate::log_debug!(
                    "audio",
                    "booster_unavailable",
                    "blink sound unavailable",
                    reason = reason
                )
            }
        }
    }
}

#[tauri::command]
pub(crate) fn booster_status() -> CommandResult<Value> {
    SERVICE
        .get()
        .map(|service| service.status())
        .ok_or_else(|| "CAPABILITY_UNAVAILABLE".to_owned())
        .map_err(CommandError::from)
}

#[tauri::command(rename_all = "snake_case")]
pub(crate) fn booster_set(enabled: bool, gain_db: f32) -> CommandResult<Value> {
    let service = SERVICE
        .get()
        .ok_or_else(|| "CAPABILITY_UNAVAILABLE".to_owned())?;
    if !gain_db.is_finite() || !(0.0..=MAX_GAIN_DB).contains(&gain_db) {
        return Err("INVALID_GAIN".into());
    }
    let next = BoosterPrefs { enabled, gain_db };
    let bytes =
        serde_json::to_vec_pretty(&prefs_json(&next)).map_err(|_| "SAVE_FAILED".to_owned())?;
    crate::atomic::write(&service.prefs_path, &bytes).map_err(|_| "SAVE_FAILED".to_owned())?;
    *crate::intake::lock(&service.prefs) = next;
    Ok(service.status())
}

/// Play the base blink at the saved gain once, for setting the level outside a match.
#[tauri::command]
pub(crate) fn booster_test() -> CommandResult<Value> {
    let service = SERVICE
        .get()
        .ok_or_else(|| "CAPABILITY_UNAVAILABLE".to_owned())?;
    service.pcm_for(BlinkKind::Blink).map_err(str::to_owned)?;
    service
        .sender
        .try_send(BlinkKind::Blink)
        .map_err(|_| "BUSY".to_owned())?;
    Ok(json!({"queued": true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kohbor_gsi::admission::parse_own_loadout;

    fn item(slot: u8, kind: BlinkKind, cooldown: i64) -> BlinkItem {
        BlinkItem {
            slot,
            kind,
            cooldown,
        }
    }

    fn snap(alive: bool, items: &[BlinkItem]) -> Option<BlinkSnapshot> {
        Some(BlinkSnapshot {
            alive: Some(alive),
            items: items.to_vec(),
        })
    }

    struct Clock(Instant);
    impl Clock {
        fn tick(&mut self, ms: u64) -> Instant {
            self.0 += Duration::from_millis(ms);
            self.0
        }
    }

    fn run(frames: &[Option<BlinkSnapshot>]) -> Vec<BlinkKind> {
        let mut detector = BlinkDetector::default();
        let mut clock = Clock(Instant::now());
        frames
            .iter()
            .filter_map(|frame| detector.observe(frame.clone(), clock.tick(100)))
            .collect()
    }

    #[test]
    fn fires_once_when_cooldown_starts() {
        let fired = run(&[
            snap(true, &[item(0, BlinkKind::Blink, 0)]),
            snap(true, &[item(0, BlinkKind::Blink, 15)]),
            snap(true, &[item(0, BlinkKind::Blink, 15)]),
            snap(true, &[item(0, BlinkKind::Blink, 14)]),
        ]);
        assert_eq!(fired, [BlinkKind::Blink]);
    }

    #[test]
    fn upgraded_daggers_report_their_kind() {
        for kind in [BlinkKind::Overwhelming, BlinkKind::Swift, BlinkKind::Arcane] {
            let fired = run(&[
                snap(true, &[item(3, kind, 0)]),
                snap(true, &[item(3, kind, 12)]),
            ]);
            assert_eq!(fired, [kind]);
        }
    }

    #[test]
    fn slot_moves_backpack_swaps_item_swaps_and_upgrades_never_fire() {
        // Moved to another inventory slot with the backpack swap cooldown.
        assert!(run(&[
            snap(true, &[item(0, BlinkKind::Blink, 0)]),
            snap(true, &[item(2, BlinkKind::Blink, 6)])
        ])
        .is_empty());
        // From backpack (not observed) into an inventory slot with a swap cooldown.
        assert!(run(&[snap(true, &[]), snap(true, &[item(1, BlinkKind::Blink, 6)])]).is_empty());
        // Another dagger kind in the same slot (upgrade or swap).
        assert!(run(&[
            snap(true, &[item(0, BlinkKind::Blink, 0)]),
            snap(true, &[item(0, BlinkKind::Arcane, 15)])
        ])
        .is_empty());
        // Two daggers trade slots.
        assert!(run(&[
            snap(
                true,
                &[item(0, BlinkKind::Blink, 0), item(1, BlinkKind::Swift, 9)]
            ),
            snap(
                true,
                &[item(0, BlinkKind::Swift, 9), item(1, BlinkKind::Blink, 0)]
            ),
        ])
        .is_empty());
    }

    #[test]
    fn damage_lock_refresher_and_cooldown_resets_never_fire() {
        assert!(run(&[
            snap(true, &[item(0, BlinkKind::Blink, 0)]),
            snap(true, &[item(0, BlinkKind::Blink, 3)])
        ])
        .is_empty());
        let fired = run(&[
            snap(true, &[item(0, BlinkKind::Blink, 0)]),
            snap(true, &[item(0, BlinkKind::Blink, 15)]),
            snap(true, &[item(0, BlinkKind::Blink, 0)]),
        ]);
        assert_eq!(fired.len(), 1, "the refresh to 0 itself does not fire");
    }

    #[test]
    fn use_after_refresher_fires_again_after_debounce() {
        let mut detector = BlinkDetector::default();
        let start = Instant::now();
        let frames = [
            (0, snap(true, &[item(0, BlinkKind::Blink, 0)])),
            (100, snap(true, &[item(0, BlinkKind::Blink, 15)])),
            (200, snap(true, &[item(0, BlinkKind::Blink, 0)])),
            (300, snap(true, &[item(0, BlinkKind::Blink, 15)])), // inside debounce
            (2_500, snap(true, &[item(0, BlinkKind::Blink, 0)])),
            (2_600, snap(true, &[item(0, BlinkKind::Blink, 15)])),
        ];
        let fired: Vec<_> = frames
            .into_iter()
            .filter_map(|(ms, frame)| detector.observe(frame, start + Duration::from_millis(ms)))
            .collect();
        assert_eq!(fired.len(), 2);
    }

    #[test]
    fn use_right_after_damage_lock_still_fires() {
        let fired = run(&[
            snap(true, &[item(0, BlinkKind::Blink, 1)]),
            snap(true, &[item(0, BlinkKind::Blink, 15)]),
        ]);
        assert_eq!(fired, [BlinkKind::Blink]);
    }

    #[test]
    fn reconnect_snapshot_with_running_cooldown_never_fires() {
        let mut detector = BlinkDetector::default();
        let now = Instant::now();
        assert_eq!(
            detector.observe(snap(true, &[item(0, BlinkKind::Blink, 12)]), now),
            None
        );
        // Reconnect: intake resets, then the first snapshot only primes.
        detector.observe(
            snap(true, &[item(0, BlinkKind::Blink, 0)]),
            now + Duration::from_millis(100),
        );
        detector.reset();
        assert_eq!(
            detector.observe(
                snap(true, &[item(0, BlinkKind::Blink, 15)]),
                now + Duration::from_millis(200)
            ),
            None
        );
    }

    #[test]
    fn death_and_respawn_snapshots_never_fire() {
        assert!(run(&[
            snap(true, &[item(0, BlinkKind::Blink, 0)]),
            snap(false, &[item(0, BlinkKind::Blink, 15)])
        ])
        .is_empty());
        assert!(run(&[
            snap(false, &[item(0, BlinkKind::Blink, 0)]),
            snap(true, &[item(0, BlinkKind::Blink, 15)])
        ])
        .is_empty());
    }

    #[test]
    fn missing_loadout_such_as_spectating_resets() {
        let fired = run(&[
            snap(true, &[item(0, BlinkKind::Blink, 0)]),
            None,
            snap(true, &[item(0, BlinkKind::Blink, 15)]),
        ]);
        assert!(fired.is_empty());
    }

    fn hero(alive: bool) -> HeroFields {
        HeroFields {
            hero_id: Field::Missing,
            level: Field::Missing,
            hp: Field::Missing,
            max_hp: Field::Missing,
            mana_percent: Field::Missing,
            alive: Field::Value(alive),
            respawn_seconds: Field::Missing,
        }
    }

    #[test]
    fn snapshot_reads_inventory_daggers_from_a_synthetic_gsi_payload() {
        let body = json!({"items": {
            "slot0": {"name": "item_blink", "cooldown": 0},
            "slot1": {"name": "item_tango", "cooldown": 0},
            "slot2": {"name": "item_arcane_blink", "cooldown": 11.2},
            "slot6": {"name": "item_swift_blink", "cooldown": 0},
            "neutral0": {"name": "empty"}
        }});
        let loadout = parse_own_loadout(&body);
        let snapshot = snapshot_from(&loadout, &hero(true)).expect("items present");
        assert_eq!(
            snapshot.items,
            [item(0, BlinkKind::Blink, 0), item(2, BlinkKind::Arcane, 12)]
        );
        assert_eq!(snapshot_from(&OwnLoadout::unknown(), &hero(true)), None);
    }

    #[test]
    fn gsi_sequence_end_to_end() {
        let frame = |cooldown: f64| {
            let body = json!({"items": {"slot4": {"name": "item_overwhelming_blink", "cooldown": cooldown}}});
            snapshot_from(&parse_own_loadout(&body), &hero(true))
        };
        let fired = run(&[frame(0.0), frame(0.0), frame(14.9), frame(14.8), frame(0.0)]);
        assert_eq!(fired, [BlinkKind::Overwhelming]);
    }

    #[test]
    fn prefs_default_off_and_clamp_gain() {
        assert_eq!(parse_prefs(b"nope"), BoosterPrefs::default());
        assert!(!BoosterPrefs::default().enabled);
        let prefs = parse_prefs(br#"{"schema_version":1,"enabled":true,"gain_db":40}"#);
        assert!(prefs.enabled);
        assert_eq!(prefs.gain_db, MAX_GAIN_DB);
    }

    #[test]
    fn resample_and_gain() {
        let pcm = kohbor_game_assets::SoundPcm {
            sample_rate: 44_100,
            channels: 2,
            samples: vec![1000; 44_100 * 2],
        };
        let mono = to_mono_48k(&pcm);
        assert_eq!(mono.len(), 48_000);
        assert!(mono.iter().all(|&s| s == 1000));
        let louder = apply_gain(&[1000, 30_000, -30_000], 6.0);
        assert!((louder[0] - 1995).abs() <= 1);
        assert_eq!(louder[1], 32_767);
        assert_eq!(louder[2], -32_768);
    }

    /// Reads the installed game (read-only). Run with `--ignored` on a machine with Dota 2.
    #[test]
    #[ignore]
    fn installed_game_blink_sounds_decode() {
        match load_from_game(crate::intake::locate_game().ok()) {
            Sounds::Loaded(map) => {
                for (kind, pcm) in &map {
                    eprintln!(
                        "{kind:?}: {} samples at 48 kHz ({} ms)",
                        pcm.len(),
                        pcm.len() / 48
                    );
                }
                assert!(map.contains_key(&BlinkKind::Blink));
            }
            Sounds::Unavailable(reason) => panic!("unavailable: {reason}"),
            Sounds::NotLoaded => unreachable!(),
        }
    }
}

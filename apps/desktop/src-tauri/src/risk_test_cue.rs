//! Test-only audible cue for 2 or more enemies missing together (count-based, test only).
//!
//! Owner instruction in chat, 2026-11-30 (translated): "Turn on the gank warning so we can test it."
//! The audible decision path of the gank evaluator (`kohbor_risk::admission`) cannot fire in a real
//! match yet, because its inputs do not exist (no certified identity, no trusted own position, no
//! pause flag, no kills/assists, no authorized critical media for `risk_alert`). This module is a
//! clearly labelled stand-in for listening tests and nothing else:
//!
//! * the trigger is the engine's count-based group event `risk_alert`: 2 or more enemies missing
//!   together (anonymous visible enemy count 2 or more below the baseline within 3 s of the drop
//!   starting, held for more than 5 s, own hero alive and in a match, 30 s cooldown). One missing
//!   enemy never plays it (owner choice 2026-11-30, "Need 2+ missing"). It is not the gank detector;
//! * the sound is the lab's original non-voice siren `lab-fable-risk_alert` (1600 ms, onset 0 ms),
//!   compiled into the app; it is NOT in `contracts/critical-media-authorized.json`, so readiness
//!   for `risk_alert` is unchanged and the siren is not authorized for the real gank cue;
//! * the audio goes through the normal audio engine at voice priority (`Control::RiskTestCue`): mute
//!   is honoured, an announcer clip preempts it, it never replaces a playing clip, and it is dropped
//!   after `RISK_TEST_CUE_WAIT_MS` rather than sounding late;
//! * the setting "Test: audible group-missing warning" is OFF by default (paused by the owner 2026-12-01: too many false alarms; thresholds need rework).
//!
//! Nothing here reads or writes evaluator inputs, and no evaluator gate or threshold changes.

use crate::command_error::{CommandError, CommandResult};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use serde_json::{json, Value};

use crate::booster::{Mono48, Player};

/// The lab clip id (banner lab output `fable/risk_alert.wav`, identical in the three fable runs).
pub(crate) const CLIP_ID: &str = "lab-fable-risk_alert";
/// SHA-256 of the audio file below, checked by a unit test.
#[cfg(test)]
pub(crate) const AUDIO_SHA256: &str =
    "36c9cbee3c170d7c84e609279591c263ca8055e4b1fbbcf68be11e0c2a28f077";
const WAV: &[u8] = include_bytes!("../resources/lab-sfx/lab-fable-risk_alert.wav");
const PREFS_FILE: &str = "risk-test-cue-prefs.json";
const PREFS_SCHEMA: u64 = 1;
const QUEUE: usize = 2;
/// Evidence log event name (module `audio`), written once per played cue.
pub(crate) const LOG_EVENT: &str = "risk_test_cue_played";

/// Decode the shipped file: RIFF/WAVE, PCM, mono, 16-bit, 48 kHz (the engine format). Anything else
/// is refused, never converted by guessing.
pub(crate) fn decode_wav(bytes: &[u8]) -> Option<Mono48> {
    if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut position = 12usize;
    let mut format_ok = false;
    while position.checked_add(8)? <= bytes.len() {
        let id = bytes.get(position..position + 4)?;
        let size = u32::from_le_bytes(bytes.get(position + 4..position + 8)?.try_into().ok()?);
        let body = position + 8;
        let end = body.checked_add(usize::try_from(size).ok()?)?;
        let chunk = bytes.get(body..end)?;
        if id == b"fmt " {
            let tag = u16::from_le_bytes(chunk.get(0..2)?.try_into().ok()?);
            let channels = u16::from_le_bytes(chunk.get(2..4)?.try_into().ok()?);
            let rate = u32::from_le_bytes(chunk.get(4..8)?.try_into().ok()?);
            let bits = u16::from_le_bytes(chunk.get(14..16)?.try_into().ok()?);
            format_ok = tag == 1 && channels == 1 && rate == 48_000 && bits == 16;
        } else if id == b"data" {
            if !format_ok || chunk.len() % 2 != 0 || chunk.is_empty() {
                return None;
            }
            let samples: Vec<i16> = chunk
                .chunks_exact(2)
                .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            return Some(Arc::from(samples.into_boxed_slice()));
        }
        position = end.checked_add(size as usize % 2)?;
    }
    None
}

/// The siren as engine PCM; `None` only if the compiled-in file were malformed (a test keeps it valid).
pub(crate) fn siren_pcm() -> Option<Mono48> {
    decode_wav(WAV)
}

/// What the capture host knows when the count-based group-missing alert fires. Anonymous counts and the game
/// clock only, for the evidence log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GroupMissingNotice {
    pub game_clock_s: Option<i64>,
    pub visible: Option<u8>,
    pub baseline: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Prefs {
    pub enabled: bool,
}

impl Default for Prefs {
    /// Off by default: the owner paused the test siren on 2026-12-01 ("too many false alarms").
    fn default() -> Self {
        Self { enabled: false }
    }
}

fn parse_prefs(bytes: &[u8]) -> Prefs {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return Prefs::default();
    };
    if value.get("schema_version").and_then(Value::as_u64) != Some(PREFS_SCHEMA) {
        return Prefs::default();
    }
    Prefs {
        enabled: value
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

fn prefs_json(prefs: &Prefs) -> Value {
    json!({"schema_version": PREFS_SCHEMA, "enabled": prefs.enabled})
}

struct Service {
    prefs_path: PathBuf,
    prefs: Mutex<Prefs>,
    sender: SyncSender<GroupMissingNotice>,
}

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();

impl Service {
    fn status(&self) -> Value {
        let prefs = *crate::intake::lock(&self.prefs);
        json!({
            "schema_version": "1.0.0",
            "enabled": prefs.enabled,
            "available": siren_pcm().is_some(),
            "clip_id": CLIP_ID,
        })
    }
}

#[cfg(test)]
thread_local! {
    /// Offers made on this thread, so a capture-host test can observe them without an audio engine.
    static OFFERED: std::cell::RefCell<Vec<GroupMissingNotice>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn take_offered_for_test() -> Vec<GroupMissingNotice> {
    OFFERED.with(|offered| std::mem::take(&mut *offered.borrow_mut()))
}

/// Called by the capture host when the count-based notice fires under its guards; never blocks.
pub(crate) fn offer(notice: GroupMissingNotice) {
    #[cfg(test)]
    OFFERED.with(|offered| offered.borrow_mut().push(notice));
    if let Some(service) = SERVICE.get() {
        if crate::intake::lock(&service.prefs).enabled {
            let _ = service.sender.try_send(notice);
        }
    }
}

/// Start the worker once. `player` hands the PCM to the native engine.
pub(crate) fn start(data_dir: &Path, player: Player) {
    let prefs_path = data_dir.join(PREFS_FILE);
    let prefs = std::fs::read(&prefs_path)
        .map(|bytes| parse_prefs(&bytes))
        .unwrap_or_default();
    let (sender, receiver) = mpsc::sync_channel(QUEUE);
    let service = Arc::new(Service {
        prefs_path,
        prefs: Mutex::new(prefs),
        sender,
    });
    if SERVICE.set(service.clone()).is_err() {
        return;
    }
    if let Err(error) = thread::Builder::new()
        .name("risk-test-cue".into())
        .spawn(move || worker(service, receiver, player))
    {
        crate::log_warn!(
            "audio",
            "risk_test_cue_worker_unavailable",
            format!("{error}")
        );
    }
}

fn worker(service: Arc<Service>, receiver: Receiver<GroupMissingNotice>, player: Player) {
    while let Ok(notice) = receiver.recv() {
        if !crate::intake::lock(&service.prefs).enabled {
            continue;
        }
        play(notice, &player);
    }
}

/// Play once and log the outcome. Split from `worker` so a test can drive it with a fake player.
fn play(notice: GroupMissingNotice, player: &Player) -> Option<&'static str> {
    let Some(pcm) = siren_pcm() else {
        crate::log_warn!(
            "audio",
            "risk_test_cue_unavailable",
            "test siren could not be decoded"
        );
        return None;
    };
    let outcome = player(pcm).unwrap_or("off");
    if matches!(outcome, "played" | "deferred_played") {
        crate::log_info!(
            "audio",
            LOG_EVENT,
            "test cue played for 2 or more enemies missing together (count-based, test only; not the gank detector)",
            clip_id = CLIP_ID,
            outcome = outcome,
            game_clock_s = notice.game_clock_s,
            visible = notice.visible,
            baseline = notice.baseline,
        );
    } else {
        crate::log_debug!(
            "audio",
            "risk_test_cue_not_played",
            "test cue not played",
            outcome = outcome,
            game_clock_s = notice.game_clock_s,
        );
    }
    Some(outcome)
}

#[tauri::command]
pub(crate) fn risk_test_cue_status() -> CommandResult<Value> {
    SERVICE
        .get()
        .map(|service| service.status())
        .ok_or_else(|| "CAPABILITY_UNAVAILABLE".to_owned())
        .map_err(CommandError::from)
}

#[tauri::command(rename_all = "snake_case")]
pub(crate) fn risk_test_cue_set(enabled: bool) -> CommandResult<Value> {
    let service = SERVICE
        .get()
        .ok_or_else(|| "CAPABILITY_UNAVAILABLE".to_owned())?;
    let next = Prefs { enabled };
    let bytes =
        serde_json::to_vec_pretty(&prefs_json(&next)).map_err(|_| "SAVE_FAILED".to_owned())?;
    crate::atomic::write(&service.prefs_path, &bytes).map_err(|_| "SAVE_FAILED".to_owned())?;
    *crate::intake::lock(&service.prefs) = next;
    Ok(service.status())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn shipped_siren_is_the_lab_file_and_decodes_to_1600_ms_with_onset_at_zero() {
        let digest = Sha256::digest(WAV);
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(hex, AUDIO_SHA256);
        let pcm = siren_pcm().expect("the compiled-in siren decodes");
        assert_eq!(pcm.len(), 76_800, "1600 ms at 48 kHz");
        let onset = pcm.iter().position(|&s| s.unsigned_abs() > 328).unwrap();
        assert!(
            onset < 48,
            "sound starts within 1 ms ({onset} samples), no leading silence"
        );
    }

    #[test]
    fn decoder_refuses_other_formats_and_truncated_data() {
        assert!(decode_wav(b"").is_none());
        assert!(decode_wav(b"RIFF\0\0\0\0WAVE").is_none());
        let mut stereo = WAV.to_vec();
        stereo[22] = 2; // channels
        assert!(decode_wav(&stereo).is_none());
        let mut rate = WAV.to_vec();
        rate[24] = 0x44; // 44.1 kHz low byte changes the rate
        assert!(decode_wav(&rate).is_none());
        assert!(decode_wav(&WAV[..WAV.len() / 2]).is_none());
    }

    #[test]
    fn siren_is_not_on_the_critical_media_authorized_list() {
        let list: Value = serde_json::from_str(include_str!(
            "../../../../contracts/critical-media-authorized.json"
        ))
        .expect("authorized list parses");
        let authorized = list["authorized"].as_array().expect("authorized array");
        assert!(authorized.iter().all(|entry| {
            entry["audio_sha256"] != AUDIO_SHA256
                && entry["clip_id"] != CLIP_ID
                && entry["event_id"] != "risk_alert"
        }));
    }

    #[test]
    fn prefs_default_off_and_corrupt_files_fall_back_to_off() {
        assert!(!Prefs::default().enabled);
        assert!(!parse_prefs(b"nope").enabled);
        assert!(!parse_prefs(br#"{"schema_version":9,"enabled":true}"#).enabled);
        assert!(!parse_prefs(br#"{"schema_version":1,"enabled":false}"#).enabled);
        assert!(parse_prefs(br#"{"schema_version":1,"enabled":true}"#).enabled);
    }

    #[test]
    fn play_hands_the_siren_to_the_player_and_reports_the_outcome() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let player: Player = Arc::new(move |pcm| {
            sink.lock().unwrap().push(pcm.len());
            Some("played")
        });
        let notice = GroupMissingNotice {
            game_clock_s: Some(612),
            visible: Some(2),
            baseline: Some(4),
        };
        assert_eq!(play(notice, &player), Some("played"));
        assert_eq!(*seen.lock().unwrap(), vec![76_800]);
        let muted: Player = Arc::new(|_| Some("muted"));
        assert_eq!(play(notice, &muted), Some("muted"));
        let off: Player = Arc::new(|_| None);
        assert_eq!(play(notice, &off), Some("off"));
    }
}

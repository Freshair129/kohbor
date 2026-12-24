//! One recording per game, and the files it writes. Runs on the worker thread only.

use super::dota_build::DotaBuild;
use super::redact::redact;
use super::service::{Message, Packet};
use super::slim::{slim, OMITTED};
use flate2::write::GzEncoder;
use flate2::Compression;
use kohbor_gsi::Phase;
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

/// Kept free below a cap so the footer itself never crosses it.
pub(crate) const FOOTER_RESERVE: u64 = 4_096;
/// GSI sends a heartbeat every second while the game runs, so this much silence means it is gone.
pub(crate) const IDLE_MS: u64 = 60_000;
/// On a recorded match, level 6 made the lines about 10 times smaller at about 0.25 ms each.
const GZIP_LEVEL: u32 = 6;
/// More than one line can grow by when it does not compress (block headers and the flush marker).
const LINE_OVERHEAD: u64 = 64;
const RANDOM_ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub(crate) per_recording: u64,
    pub(crate) total: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            per_recording: 500_000_000,
            total: 2_000_000_000,
        }
    }
}

/// What stays the same for the whole app process, across switch off and on.
#[derive(Default)]
pub(crate) struct RunIdentity {
    run_id: OnceLock<String>,
    captures: AtomicU32,
    kohbor_build: OnceLock<Value>,
}

/// Facts the host provides; tests inject their own.
#[derive(Clone)]
pub(crate) struct Settings {
    /// The LAB-003 `BuildRecord` of this process.
    pub(crate) kohbor_build: Arc<dyn Fn() -> Value + Send + Sync>,
    pub(crate) dota_build: Arc<dyn Fn() -> DotaBuild + Send + Sync>,
    pub(crate) ui_run_id: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    pub(crate) identity: Arc<RunIdentity>,
    pub(crate) limits: Limits,
}

impl Settings {
    /// Hashing the executable takes a moment, so the worker asks for this before the first payload.
    pub(crate) fn kohbor_build(&self) -> &Value {
        self.identity
            .kohbor_build
            .get_or_init(|| (self.kohbor_build)())
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Recording {
    pub(crate) capture_id: String,
    pub(crate) packets_written: u64,
    pub(crate) bytes: u64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Snapshot {
    pub(crate) run_id: Option<String>,
    pub(crate) recording: Option<Recording>,
    /// Bytes under `matches/` at the last start or write; `None` until a game was seen.
    pub(crate) total_bytes: Option<u64>,
    pub(crate) cap_reached: bool,
    /// Dropped packets of finished recordings in this process.
    pub(crate) packets_dropped: u64,
    /// Why the current game is not being recorded.
    pub(crate) blocked: Option<&'static str>,
    pub(crate) last_stop_reason: Option<&'static str>,
    pub(crate) last_error: Option<&'static str>,
}

/// The recording file, counting what reaches it: the caps are about bytes on disk.
struct Counted {
    file: fs::File,
    bytes: u64,
}

impl Write for Counted {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let taken = self.file.write(buffer)?;
        self.bytes += taken as u64;
        Ok(taken)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

struct Active {
    dir: PathBuf,
    stream: GzEncoder<Counted>,
    header_bytes: u64,
    /// Bytes of the other recordings when this one started.
    others: u64,
    written: u64,
}

/// The game being heard, recorded or not.
struct Game {
    match_id: Option<String>,
    phase: Phase,
    last_unix_ms: u64,
    last_mono_ms: u64,
    /// `None` once recording stopped at a limit or a write error; the game is not restarted.
    active: Option<Active>,
}

#[derive(Serialize)]
struct Line<'a> {
    seq: u64,
    ts_utc_ms: u64,
    mono_ms: u64,
    body: &'a Value,
}

pub(crate) struct Recorder {
    root: PathBuf,
    settings: Settings,
    /// Packets the intake could not queue, not yet counted in a footer.
    drops: Arc<AtomicU64>,
    game: Option<Game>,
    snapshot: Snapshot,
}

impl Recorder {
    pub(crate) fn new(root: PathBuf, settings: Settings, drops: Arc<AtomicU64>) -> Self {
        Self {
            root,
            settings,
            drops,
            game: None,
            snapshot: Snapshot::default(),
        }
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        self.snapshot.clone()
    }

    pub(crate) fn handle(&mut self, message: Message) {
        match message {
            Message::Packet(packet) => self.packet(*packet),
            Message::Left { unix_ms } => self.stop("game_left", unix_ms),
            Message::Alive { unix_ms, mono_ms } => {
                if let Some(game) = self.game.as_mut() {
                    game.last_unix_ms = unix_ms;
                    game.last_mono_ms = mono_ms;
                }
            }
            Message::Wake => {}
        }
    }

    /// End a game that stopped sending without a menu payload (crash, closed game).
    pub(crate) fn tick(&mut self, mono_ms: u64) {
        let Some(game) = self.game.as_ref() else {
            return;
        };
        if mono_ms.saturating_sub(game.last_mono_ms) >= IDLE_MS {
            self.stop("source_silent", game.last_unix_ms);
        }
    }

    /// The game is over for the recorder: write the footer and forget the game.
    pub(crate) fn stop(&mut self, reason: &'static str, unix_ms: u64) {
        if self.game.is_none() {
            return;
        }
        self.finish(reason, unix_ms);
        self.game = None;
        self.snapshot.blocked = None;
    }

    fn packet(&mut self, mut packet: Packet) {
        let changed = self.game.as_ref().and_then(|game| {
            let new_id = matches!(
                (&game.match_id, &packet.match_id),
                (Some(old), Some(new)) if old != new
            );
            if new_id {
                Some("match_changed")
            } else if game.phase == Phase::PostGame
                && matches!(packet.phase, Phase::Draft | Phase::Pregame)
            {
                Some("new_game")
            } else {
                None
            }
        });
        if let Some(reason) = changed {
            self.stop(reason, packet.unix_ms);
        }
        if self.game.is_none() {
            let active = self.start(&packet);
            self.game = Some(Game {
                match_id: packet.match_id.clone(),
                phase: packet.phase,
                last_unix_ms: packet.unix_ms,
                last_mono_ms: packet.mono_ms,
                active,
            });
        }
        let Some(game) = self.game.as_mut() else {
            return;
        };
        if packet.match_id.is_some() {
            game.match_id = packet.match_id.take();
        }
        game.phase = packet.phase;
        game.last_unix_ms = packet.unix_ms;
        game.last_mono_ms = packet.mono_ms;
        self.write(packet);
    }

    fn write(&mut self, mut packet: Packet) {
        let limits = self.settings.limits;
        let Some(active) = self.game.as_mut().and_then(|game| game.active.as_mut()) else {
            // Nothing is recording this game, so its drops belong to no footer.
            self.drops.store(0, Ordering::Relaxed);
            return;
        };
        redact(&mut packet.body);
        slim(&mut packet.body);
        let line = Line {
            seq: active.written,
            ts_utc_ms: packet.unix_ms,
            mono_ms: packet.mono_ms,
            body: &packet.body,
        };
        let Ok(mut bytes) = serde_json::to_vec(&line) else {
            self.drops.fetch_add(1, Ordering::Relaxed);
            return;
        };
        bytes.push(b'\n');
        // The line's compressed size is not known yet, so it is counted as plain text.
        let own = active.header_bytes
            + active.stream.get_ref().bytes
            + bytes.len() as u64
            + LINE_OVERHEAD
            + FOOTER_RESERVE;
        let limit = if own > limits.per_recording {
            Some("size_limit")
        } else if active.others + own > limits.total {
            Some("total_size_limit")
        } else {
            None
        };
        if let Some(reason) = limit {
            self.block(reason, packet.unix_ms);
            return;
        }
        // A sync flush per line: whatever was written can be read even if the app dies.
        let stored = active
            .stream
            .write_all(&bytes)
            .and_then(|()| active.stream.flush());
        if stored.is_err() {
            self.drops.fetch_add(1, Ordering::Relaxed);
            self.snapshot.last_error = Some("write_failed");
            self.block("write_failed", packet.unix_ms);
            return;
        }
        active.written += 1;
        let on_disk = active.header_bytes + active.stream.get_ref().bytes;
        self.snapshot.total_bytes = Some(active.others + on_disk);
        if let Some(recording) = self.snapshot.recording.as_mut() {
            recording.packets_written = active.written;
            recording.bytes = on_disk;
        }
    }

    /// Stop writing this game. Nothing is deleted.
    fn block(&mut self, reason: &'static str, unix_ms: u64) {
        self.finish(reason, unix_ms);
        self.snapshot.blocked = Some(reason);
        if reason == "total_size_limit" {
            self.snapshot.cap_reached = true;
        }
    }

    fn start(&mut self, packet: &Packet) -> Option<Active> {
        match self.create(packet) {
            Ok(active) => Some(active),
            Err(reason) => {
                self.snapshot.blocked = Some(reason);
                if reason == "total_size_limit" {
                    self.snapshot.cap_reached = true;
                } else {
                    self.snapshot.last_error = Some(reason);
                }
                crate::log_warn!(
                    "lab",
                    "match_recording_not_started",
                    "match recording did not start",
                    reason = reason
                );
                None
            }
        }
    }

    fn create(&mut self, packet: &Packet) -> Result<Active, &'static str> {
        let others = used_bytes(&self.root).map_err(|_| "write_failed")?;
        self.snapshot.total_bytes = Some(others);
        if others.saturating_add(FOOTER_RESERVE) >= self.settings.limits.total {
            return Err("total_size_limit");
        }
        let run_id = self.run_id(packet.unix_ms).ok_or("write_failed")?;
        let number = self
            .settings
            .identity
            .captures
            .fetch_add(1, Ordering::Relaxed)
            + 1;
        let capture_id = format!("{run_id}.m{number:02}");
        self.snapshot.run_id = Some(run_id.clone());
        let header = serde_json::to_vec_pretty(&json!({
            "schema": "kohbor.match-recording",
            "schema_version": 2,
            "capture_id": capture_id,
            "run_id": run_id,
            "ui_run_id": (self.settings.ui_run_id)(),
            "started_utc_ms": packet.unix_ms,
            "started_mono_ms": packet.mono_ms,
            "kohbor_build": self.settings.kohbor_build(),
            "dota_build": (self.settings.dota_build)(),
            "os_build": null,
            "omitted": OMITTED,
        }))
        .map_err(|_| "write_failed")?;
        let header_bytes = header.len() as u64;
        if others + header_bytes + FOOTER_RESERVE > self.settings.limits.total {
            return Err("total_size_limit");
        }
        let matches = self.root.join("matches");
        fs::create_dir_all(&matches).map_err(|_| "write_failed")?;
        let dir = matches.join(&capture_id);
        fs::create_dir(&dir).map_err(|_| "write_failed")?;
        crate::atomic::write(&dir.join("header.json"), &header).map_err(|_| "write_failed")?;
        let file = fs::OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(dir.join("gsi.jsonl.gz"))
            .map_err(|_| "write_failed")?;
        self.snapshot.recording = Some(Recording {
            capture_id,
            packets_written: 0,
            bytes: header_bytes,
        });
        self.snapshot.cap_reached = false;
        self.snapshot.last_error = None;
        crate::log_info!("lab", "match_recording_started", "match recording started");
        Ok(Active {
            dir,
            stream: GzEncoder::new(Counted { file, bytes: 0 }, Compression::new(GZIP_LEVEL)),
            header_bytes,
            others,
            written: 0,
        })
    }

    fn finish(&mut self, reason: &'static str, unix_ms: u64) {
        let Some(mut active) = self.game.as_mut().and_then(|game| game.active.take()) else {
            return;
        };
        let dropped = self.drops.swap(0, Ordering::Relaxed);
        let end = (self.settings.dota_build)();
        let footer = serde_json::to_vec_pretty(&json!({
            "ended_utc_ms": unix_ms,
            "stop_reason": reason,
            "packets_written": active.written,
            "packets_dropped": dropped,
            "dota_build_at_end": {
                "client_version": end.client_version,
                "server_version": end.server_version,
                "source_revision": end.source_revision,
                "steam_build_id": end.steam_build_id,
            },
        }));
        let synced = active
            .stream
            .try_finish()
            .and_then(|()| active.stream.get_ref().file.sync_all());
        let written = footer
            .map_err(io::Error::other)
            .and_then(|bytes| crate::atomic::write(&active.dir.join("footer.json"), &bytes));
        if synced.is_err() || written.is_err() {
            self.snapshot.last_error = Some("footer_write_failed");
        }
        self.snapshot.recording = None;
        self.snapshot.packets_dropped += dropped;
        self.snapshot.last_stop_reason = Some(reason);
        crate::log_info!(
            "lab",
            "match_recording_stopped",
            "match recording stopped",
            reason = reason,
            packets_written = active.written,
            packets_dropped = dropped
        );
    }

    fn run_id(&self, unix_ms: u64) -> Option<String> {
        if let Some(existing) = self.settings.identity.run_id.get() {
            return Some(existing.clone());
        }
        let random = crate::secrets::random::<5>()?;
        let suffix: String = random
            .iter()
            .map(|byte| RANDOM_ALPHABET[usize::from(byte & 0x1f)] as char)
            .collect();
        let build = self.settings.kohbor_build();
        let sha = build["git_sha_short"]
            .as_str()
            .filter(|sha| sha.len() == 9 && sha.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| "nosha".to_owned());
        let dirty = if build["git_dirty"] == true {
            "-dirty"
        } else {
            ""
        };
        let run_id = format!("{}-rec-{sha}{dirty}-{suffix}", compact_utc(unix_ms));
        Some(self.settings.identity.run_id.get_or_init(|| run_id).clone())
    }
}

/// Bytes of every file under `<root>/matches`. A folder that does not exist yet is empty.
pub(crate) fn used_bytes(root: &Path) -> io::Result<u64> {
    let captures = match fs::read_dir(root.join("matches")) {
        Ok(captures) => captures,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut total = 0_u64;
    for capture in captures {
        let capture = capture?;
        // `DirEntry::metadata` does not follow links.
        if !capture.metadata()?.is_dir() {
            continue;
        }
        for file in fs::read_dir(capture.path())? {
            total = total.saturating_add(file?.metadata()?.len());
        }
    }
    Ok(total)
}

/// `YYYYMMDDThhmmssZ` in UTC.
fn compact_utc(unix_ms: u64) -> String {
    let seconds = unix_ms / 1_000;
    let z = (seconds / 86_400) as i64 + 719_468;
    let era = z / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let day_seconds = seconds % 86_400;
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        day_seconds / 3_600,
        day_seconds % 3_600 / 60,
        day_seconds % 60
    )
}

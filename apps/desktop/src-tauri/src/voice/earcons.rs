//! C6 interface sounds on the voice side (VOICE-006, EVENT-AUDIO-SPEC section 4): the trigger
//! points and the loading of the four short cues (open: a tone; got-it, no, blocked: spoken words).
//!
//! What this module is, and is not:
//!
//! * A cue is one `Control::InterfaceSound` offer to the audio engine: a bounded `try_send`, never
//!   a wait. The engine admits it at once or drops it (it is never queued, and it is dropped while
//!   any class plays, including a spoken answer). Nothing here can delay or change the voice turn,
//!   the critical cancel of VOICE-006 or the orb ring: the cue observer only reads the closed
//!   `VoiceEvent` the ring already reads, and a panic in it is caught.
//! * The trigger points follow `voice-ingame-interaction-20261216/SPEC.md` section 3.1:
//!   `open` when the microphone opens (`Listening`), `got-it` when the capture closed with usable
//!   input (`Transcribing`; a press under 250 ms is `Cancelled(ShortInput)` and stays silent),
//!   `no` when the turn failed or the player cancelled it, `blocked` when a press was refused
//!   (opt-in off) or the host cannot take it (stopped), at most once per 10 s.
//! * The sound files are read defensively. A missing, unreadable or invalid file means that cue is
//!   silent and a closed status name is logged. It is never an error shown to the player and never
//!   a failed voice turn.
//! * Voice, microphone and screen data stay local: a cue carries no text and no audio of the
//!   player, and the log carries closed names only.
#![allow(dead_code)] // reached through the host

use super::worker::{CancelKind, VoiceEvent};
use crate::audio::interface::InterfaceCue;
use kohbor_audio::pcm::{decode_wav, duration_ms, Pcm};
use kohbor_voice::Millis;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

/// A cue file larger than this is refused unread (the four files are a few tens of kilobytes).
pub(crate) const MAX_CUE_BYTES: u64 = 1_048_576;
/// A longer sound is not an interface cue; it would hold the lane for the next turn.
pub(crate) const MAX_CUE_MS: u32 = 2_000;
/// The `blocked` cue plays at most once in this window (SPEC section 1, trigger table).
pub(crate) const BLOCKED_MIN_GAP_MS: Millis = 10_000;
const NEVER: u64 = u64::MAX;

/// The engine side of a cue, behind a seam so tests never touch an audio device.
pub(crate) trait InterfaceTx: Send + Sync {
    /// Offer one cue. False when the engine could not take it (lane full, shutting down).
    fn interface_sound(&self, cue: InterfaceCue, pcm: Pcm) -> bool;
}

impl InterfaceTx for crate::audio::lanes::EngineTx {
    fn interface_sound(&self, cue: InterfaceCue, pcm: Pcm) -> bool {
        self.control(crate::audio::lanes::Control::InterfaceSound { cue, pcm })
            .is_ok()
    }
}

/// How one cue file loaded. Closed names for the log; no path and no error text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CueStatus {
    Loaded,
    /// The file does not exist (or no resource folder was given).
    Missing,
    /// The file exists but could not be read.
    Unreadable,
    /// The bytes are not the accepted WAV profile, or the file is oversized.
    Invalid,
    /// The sound is longer than `MAX_CUE_MS`.
    TooLong,
}

impl CueStatus {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            CueStatus::Loaded => "loaded",
            CueStatus::Missing => "missing",
            CueStatus::Unreadable => "unreadable",
            CueStatus::Invalid => "invalid",
            CueStatus::TooLong => "too_long",
        }
    }
}

fn index(cue: InterfaceCue) -> usize {
    match cue {
        InterfaceCue::Open => 0,
        InterfaceCue::GotIt => 1,
        InterfaceCue::No => 2,
        InterfaceCue::Blocked => 3,
    }
}

/// The four cues, decoded once at startup.
pub(crate) struct InterfaceSounds {
    pcm: [Option<Pcm>; 4],
    status: [CueStatus; 4],
}

impl InterfaceSounds {
    /// No cue is available: every cue is silent.
    pub(crate) fn silent(status: CueStatus) -> Self {
        Self {
            pcm: [None, None, None, None],
            status: [status; 4],
        }
    }

    /// Read `interface-open.wav` and the other three from `dir` (the app's
    /// `resources/interface-sfx/`). Never fails: a cue that cannot be loaded is silent.
    pub(crate) fn load(dir: Option<&Path>) -> Self {
        let Some(dir) = dir else {
            return Self::silent(CueStatus::Missing);
        };
        let mut sounds = Self::silent(CueStatus::Missing);
        for cue in InterfaceCue::ALL {
            let (pcm, status) = load_one(&dir.join(cue.file_name()));
            sounds.pcm[index(cue)] = pcm;
            sounds.status[index(cue)] = status;
        }
        sounds
    }

    /// Build the set from decoded sounds (tests and synthetic stand-ins).
    pub(crate) fn from_pcm(entries: &[(InterfaceCue, Pcm)]) -> Self {
        let mut sounds = Self::silent(CueStatus::Missing);
        for (cue, pcm) in entries {
            sounds.pcm[index(*cue)] = Some(Arc::clone(pcm));
            sounds.status[index(*cue)] = CueStatus::Loaded;
        }
        sounds
    }

    pub(crate) fn pcm(&self, cue: InterfaceCue) -> Option<&Pcm> {
        self.pcm[index(cue)].as_ref()
    }

    pub(crate) fn status(&self, cue: InterfaceCue) -> CueStatus {
        self.status[index(cue)]
    }

    /// One log line with the closed status name of each cue. No path, no text.
    pub(crate) fn log_status(&self) {
        crate::log_info!(
            "voice",
            "interface_sounds",
            "interface sound files",
            open = self.status(InterfaceCue::Open).as_str(),
            got_it = self.status(InterfaceCue::GotIt).as_str(),
            no = self.status(InterfaceCue::No).as_str(),
            blocked = self.status(InterfaceCue::Blocked).as_str()
        );
    }
}

fn load_one(path: &Path) -> (Option<Pcm>, CueStatus) {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (None, CueStatus::Missing)
        }
        Err(_) => return (None, CueStatus::Unreadable),
    };
    let mut bytes = Vec::new();
    if file
        .take(MAX_CUE_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .is_err()
    {
        return (None, CueStatus::Unreadable);
    }
    if bytes.len() as u64 > MAX_CUE_BYTES {
        return (None, CueStatus::Invalid);
    }
    match decode_wav(&bytes) {
        None => (None, CueStatus::Invalid),
        Some(pcm) if duration_ms(&pcm) > MAX_CUE_MS => (None, CueStatus::TooLong),
        Some(pcm) => (Some(pcm), CueStatus::Loaded),
    }
}

/// The cue a voice event calls for, if any. `Cancelled(ShortInput)` is deliberately silent (an
/// accidental chord costs nothing), as are preemptions by game audio and a finished turn.
pub(crate) fn cue_for(event: &VoiceEvent) -> Option<InterfaceCue> {
    match event {
        VoiceEvent::Listening => Some(InterfaceCue::Open),
        VoiceEvent::Transcribing => Some(InterfaceCue::GotIt),
        VoiceEvent::MicConsentOff => Some(InterfaceCue::Blocked),
        VoiceEvent::Cancelled(CancelKind::UserCancel) => Some(InterfaceCue::No),
        VoiceEvent::Failed { .. } => Some(InterfaceCue::No),
        VoiceEvent::Preparing
        | VoiceEvent::Answering
        | VoiceEvent::Speaking
        | VoiceEvent::Completed
        | VoiceEvent::SttModel(_)
        | VoiceEvent::TtsModel(_)
        | VoiceEvent::Cancelled(_)
        | VoiceEvent::Stopped => None,
    }
}

struct Ready {
    sounds: InterfaceSounds,
    tx: Arc<dyn InterfaceTx>,
}

/// The trigger side: turns voice events into cue offers. Built with the host; the sounds and the
/// engine seam are attached once at startup. Until then every cue is silent.
pub(crate) struct Earcons {
    ready: OnceLock<Ready>,
    now: Arc<dyn Fn() -> Millis + Send + Sync>,
    last_blocked_ms: AtomicU64,
}

impl Earcons {
    pub(crate) fn new(now: Arc<dyn Fn() -> Millis + Send + Sync>) -> Self {
        Self {
            ready: OnceLock::new(),
            now,
            last_blocked_ms: AtomicU64::new(NEVER),
        }
    }

    /// Attach the sounds and the engine seam. Set once; a second call is ignored.
    pub(crate) fn set(&self, sounds: InterfaceSounds, tx: Arc<dyn InterfaceTx>) {
        let _ = self.ready.set(Ready { sounds, tx });
    }

    /// Called for every voice event, next to the orb ring. Reads the event, offers at most one cue,
    /// never blocks, never panics out.
    pub(crate) fn observe(&self, event: &VoiceEvent) {
        let Some(cue) = cue_for(event) else {
            return;
        };
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.play(cue)));
    }

    /// A press the host could not take (stopped host): the `blocked` cue, rate limited.
    pub(crate) fn blocked_press(&self) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.play(InterfaceCue::Blocked)
        }));
    }

    fn play(&self, cue: InterfaceCue) {
        let Some(ready) = self.ready.get() else {
            return;
        };
        let Some(pcm) = ready.sounds.pcm(cue) else {
            return;
        };
        if cue == InterfaceCue::Blocked && !self.blocked_allowed() {
            return;
        }
        // A refused offer (lane full, engine stopping) is a dropped cue, nothing more.
        let _ = ready.tx.interface_sound(cue, Arc::clone(pcm));
    }

    fn blocked_allowed(&self) -> bool {
        let now = (self.now)();
        let last = self.last_blocked_ms.load(Ordering::SeqCst);
        if last != NEVER && now.saturating_sub(last) < BLOCKED_MIN_GAP_MS {
            return false;
        }
        self.last_blocked_ms.store(now, Ordering::SeqCst);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kohbor_voice::pipeline::{FailureKind, FailureStage};
    use std::sync::Mutex;

    /// A 48 kHz mono 16-bit WAV of `samples` zero samples (a synthetic stand-in, never a file in git).
    fn wav(samples: usize) -> Vec<u8> {
        let data = samples * 2;
        let mut out = Vec::with_capacity(44 + data);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((36 + data) as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&48_000u32.to_le_bytes());
        out.extend_from_slice(&96_000u32.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data as u32).to_le_bytes());
        out.resize(44 + data, 0);
        out
    }

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kohbor-earcons-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The four bundled files in `resources/interface-sfx/` all pass the loader's rules (accepted
    /// PCM profile, at most `MAX_CUE_MS`), so a bad committed file is caught here and not by a silent cue.
    #[test]
    fn bundled_interface_sfx_all_load() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/interface-sfx");
        let sounds = InterfaceSounds::load(Some(&dir));
        for cue in InterfaceCue::ALL {
            assert_eq!(sounds.status(cue), CueStatus::Loaded, "{cue:?}");
            let ms = duration_ms(sounds.pcm(cue).expect("loaded cue has samples"));
            assert!(ms > 0 && ms <= 1_000, "{cue:?} is {ms} ms");
        }
        // The open cue plays while the microphone opens: it stays a short non-spoken sound.
        let open_ms = duration_ms(sounds.pcm(InterfaceCue::Open).unwrap());
        assert!(open_ms <= 250, "open cue is {open_ms} ms");
    }

    #[derive(Default)]
    struct FakeTx {
        offered: Mutex<Vec<(InterfaceCue, usize)>>,
        refuse: std::sync::atomic::AtomicBool,
    }
    impl InterfaceTx for FakeTx {
        fn interface_sound(&self, cue: InterfaceCue, pcm: Pcm) -> bool {
            if self.refuse.load(Ordering::SeqCst) {
                return false;
            }
            self.offered.lock().unwrap().push((cue, pcm.len()));
            true
        }
    }

    fn all_sounds() -> InterfaceSounds {
        let pcm: Pcm = Arc::from(vec![1_i16; 480].into_boxed_slice());
        InterfaceSounds::from_pcm(&[
            (InterfaceCue::Open, pcm.clone()),
            (InterfaceCue::GotIt, pcm.clone()),
            (InterfaceCue::No, pcm.clone()),
            (InterfaceCue::Blocked, pcm),
        ])
    }

    fn earcons(clock: Arc<AtomicU64>) -> (Earcons, Arc<FakeTx>) {
        let earcons = Earcons::new(Arc::new(move || clock.load(Ordering::SeqCst)));
        let tx = Arc::new(FakeTx::default());
        earcons.set(all_sounds(), tx.clone());
        (earcons, tx)
    }

    fn cues(tx: &FakeTx) -> Vec<InterfaceCue> {
        tx.offered.lock().unwrap().iter().map(|c| c.0).collect()
    }

    #[test]
    fn trigger_points_follow_the_voice_events() {
        let failed = VoiceEvent::Failed {
            stage: FailureStage::Stt,
            kind: FailureKind::Timeout,
        };
        let table = [
            (VoiceEvent::Listening, Some(InterfaceCue::Open)),
            (VoiceEvent::Transcribing, Some(InterfaceCue::GotIt)),
            (VoiceEvent::MicConsentOff, Some(InterfaceCue::Blocked)),
            (
                VoiceEvent::Cancelled(CancelKind::UserCancel),
                Some(InterfaceCue::No),
            ),
            (failed, Some(InterfaceCue::No)),
            (VoiceEvent::Preparing, None),
            (VoiceEvent::Answering, None),
            (VoiceEvent::Speaking, None),
            (VoiceEvent::Completed, None),
            (VoiceEvent::Stopped, None),
            (VoiceEvent::Cancelled(CancelKind::ShortInput), None),
            (VoiceEvent::Cancelled(CancelKind::CriticalPreempt), None),
            (VoiceEvent::Cancelled(CancelKind::AnnouncerPreempt), None),
            (VoiceEvent::Cancelled(CancelKind::Superseded), None),
            (
                VoiceEvent::Cancelled(CancelKind::ReleasedWhilePreparing),
                None,
            ),
            (VoiceEvent::Cancelled(CancelKind::Other), None),
        ];
        for (event, want) in table {
            assert_eq!(cue_for(&event), want, "{event:?}");
        }
    }

    #[test]
    fn observe_offers_the_cue_and_nothing_else() {
        let (earcons, tx) = earcons(Arc::new(AtomicU64::new(0)));
        earcons.observe(&VoiceEvent::Preparing);
        earcons.observe(&VoiceEvent::Listening);
        earcons.observe(&VoiceEvent::Transcribing);
        earcons.observe(&VoiceEvent::Completed);
        assert_eq!(cues(&tx), vec![InterfaceCue::Open, InterfaceCue::GotIt]);
    }

    #[test]
    fn nothing_plays_before_the_sounds_are_attached_and_a_refused_offer_is_harmless() {
        let earcons = Earcons::new(Arc::new(|| 0));
        earcons.observe(&VoiceEvent::Listening);
        earcons.blocked_press();
        let (earcons, tx) = earcons_with_refusing_tx();
        earcons.observe(&VoiceEvent::Listening);
        assert!(cues(&tx).is_empty());
    }

    fn earcons_with_refusing_tx() -> (Earcons, Arc<FakeTx>) {
        let (earcons, tx) = earcons(Arc::new(AtomicU64::new(0)));
        tx.refuse.store(true, Ordering::SeqCst);
        (earcons, tx)
    }

    #[test]
    fn blocked_plays_at_most_once_per_ten_seconds() {
        let clock = Arc::new(AtomicU64::new(1_000));
        let (earcons, tx) = earcons(clock.clone());
        earcons.observe(&VoiceEvent::MicConsentOff);
        clock.store(1_000 + BLOCKED_MIN_GAP_MS - 1, Ordering::SeqCst);
        earcons.blocked_press();
        earcons.observe(&VoiceEvent::MicConsentOff);
        assert_eq!(cues(&tx), vec![InterfaceCue::Blocked]);
        clock.store(1_000 + BLOCKED_MIN_GAP_MS, Ordering::SeqCst);
        earcons.blocked_press();
        assert_eq!(cues(&tx), vec![InterfaceCue::Blocked; 2]);
    }

    #[test]
    fn a_missing_cue_is_silent_and_the_others_still_play() {
        let pcm: Pcm = Arc::from(vec![1_i16; 480].into_boxed_slice());
        let earcons = Earcons::new(Arc::new(|| 0));
        let tx = Arc::new(FakeTx::default());
        earcons.set(
            InterfaceSounds::from_pcm(&[(InterfaceCue::Open, pcm)]),
            tx.clone(),
        );
        earcons.observe(&VoiceEvent::Listening);
        earcons.observe(&VoiceEvent::Transcribing);
        assert_eq!(cues(&tx), vec![InterfaceCue::Open]);
    }

    #[test]
    fn loading_is_defensive_and_every_status_is_a_closed_name() {
        let dir = temp_dir("load");
        // open: good; got-it: absent; no: not a WAV; blocked: too long (2,001 ms).
        std::fs::write(dir.join("interface-open.wav"), wav(4_800)).unwrap();
        std::fs::write(dir.join("interface-no.wav"), b"not a wav").unwrap();
        std::fs::write(dir.join("interface-blocked.wav"), wav(96_100)).unwrap();
        let sounds = InterfaceSounds::load(Some(&dir));
        assert_eq!(sounds.status(InterfaceCue::Open), CueStatus::Loaded);
        assert_eq!(sounds.pcm(InterfaceCue::Open).map(|p| p.len()), Some(4_800));
        assert_eq!(sounds.status(InterfaceCue::GotIt), CueStatus::Missing);
        assert_eq!(sounds.status(InterfaceCue::No), CueStatus::Invalid);
        assert_eq!(sounds.status(InterfaceCue::Blocked), CueStatus::TooLong);
        for cue in [InterfaceCue::GotIt, InterfaceCue::No, InterfaceCue::Blocked] {
            assert!(sounds.pcm(cue).is_none(), "{cue:?} is silent");
        }
        let names: Vec<_> = InterfaceCue::ALL
            .iter()
            .map(|cue| sounds.status(*cue).as_str())
            .collect();
        assert_eq!(names, ["loaded", "missing", "invalid", "too_long"]);
        sounds.log_status();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn no_folder_and_a_folder_that_is_a_file_are_silent_not_errors() {
        let sounds = InterfaceSounds::load(None);
        for cue in InterfaceCue::ALL {
            assert_eq!(sounds.status(cue), CueStatus::Missing);
            assert!(sounds.pcm(cue).is_none());
        }
        let dir = temp_dir("notdir");
        let file = dir.join("occupied");
        std::fs::write(&file, b"x").unwrap();
        let sounds = InterfaceSounds::load(Some(&file));
        for cue in InterfaceCue::ALL {
            assert!(sounds.pcm(cue).is_none());
            assert_ne!(sounds.status(cue), CueStatus::Loaded);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_oversized_file_is_refused_without_reading_it_whole() {
        let dir = temp_dir("big");
        std::fs::write(
            dir.join("interface-open.wav"),
            vec![0_u8; MAX_CUE_BYTES as usize + 10],
        )
        .unwrap();
        let sounds = InterfaceSounds::load(Some(&dir));
        assert_eq!(sounds.status(InterfaceCue::Open), CueStatus::Invalid);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_cue_source_has_no_text_or_audio_of_the_player() {
        // A cue offer carries the cue name and the decoded sound only: the seam has no other
        // argument, so no transcript, answer text or microphone sample can reach the engine here.
        let source = include_str!("earcons.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        for forbidden in ["Transcript", "AnswerText", "PcmHandoff", "read(&mut"] {
            assert!(
                !production.contains(forbidden),
                "earcons.rs production code names {forbidden}"
            );
        }
    }
}

//! Last-turn panel data (demo feedback): what the microphone heard and what the speech-to-text
//! and the answer returned, for the control window only.
//!
//! OPEN PRIVACY DECISION (owner): the closed `voice_status` reply and its shared fixture promise
//! "no speech and no text". The transcript is the user's own speech shown back to the same user
//! on the same PC, but it is still text, so it lives behind a SEPARATE command (`voice_last_turn`,
//! control window only) and, for now, behind demo mode (`KOHBOR_DEMO=1`). Outside demo mode the
//! cell records nothing at all (not even in memory) and the command returns `None`.
//!
//! Rules kept here: one turn only, overwritten by the next press; memory only (never a file, a
//! log line or the network; `Debug` is redacted); gone when the process exits.
//!
//! The pipeline crate is untouched: three thin provider wrappers (`TapStt`, `TapAnswer`,
//! `TapTts`) observe the calls the pipeline already makes. The answer provider returns the whole
//! reply at once, so `answer_ms` is the full answer time, not a first-token time.

use kohbor_voice::answer::{AnswerProvider, AnswerReply};
use kohbor_voice::pcm::PcmHandoff;
use kohbor_voice::stt::{SttProvider, SttReply, Transcript};
use kohbor_voice::tts::{TtsProvider, TtsReadiness, TtsReply};
use serde::Serialize;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

const SAMPLE_RATE_HZ: u64 = 16_000;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// Closed reply of `voice_last_turn`. Text fields hold the user's own speech and the answer.
#[derive(Clone, Default, PartialEq, Eq, Serialize)]
pub(crate) struct LastTurn {
    /// Seconds of audio the microphone delivered, in milliseconds (proves audio arrived).
    pub(crate) mic_ms: Option<u64>,
    /// Loudest sample as a percent of full scale (0 = silence).
    pub(crate) peak_pct: Option<u8>,
    /// The press was too short to send to the speech-to-text.
    pub(crate) short_input: bool,
    /// What the speech-to-text returned. `Some("")` means it ran and heard no words.
    pub(crate) transcript: Option<String>,
    pub(crate) answer: Option<String>,
    pub(crate) stt_ms: Option<u64>,
    pub(crate) answer_ms: Option<u64>,
    pub(crate) tts_first_audio_ms: Option<u64>,
}

impl fmt::Debug for LastTurn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LastTurn")
            .field("mic_ms", &self.mic_ms)
            .field("text", &"<redacted>")
            .finish()
    }
}

#[derive(Default)]
struct Slot {
    began: bool,
    turn: LastTurn,
}

/// Shared in-memory cell. Disabled cells ignore every write.
#[derive(Clone)]
pub(crate) struct LastTurnCell {
    enabled: bool,
    slot: Arc<Mutex<Slot>>,
}

impl LastTurnCell {
    pub(crate) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            slot: Arc::new(Mutex::new(Slot::default())),
        }
    }

    pub(crate) fn disabled() -> Self {
        Self::new(false)
    }

    /// A new press started a turn: forget the previous one.
    pub(crate) fn begin_turn(&self) {
        if self.enabled {
            *lock(&self.slot) = Slot {
                began: true,
                turn: LastTurn::default(),
            };
        }
    }

    pub(crate) fn mark_short_input(&self) {
        self.write(|t| t.short_input = true);
    }

    fn write(&self, f: impl FnOnce(&mut LastTurn)) {
        if self.enabled {
            let mut slot = lock(&self.slot);
            slot.began = true;
            f(&mut slot.turn);
        }
    }

    /// The turn so far; `None` when disabled or no turn has started.
    pub(crate) fn snapshot(&self) -> Option<LastTurn> {
        if !self.enabled {
            return None;
        }
        let slot = lock(&self.slot);
        slot.began.then(|| slot.turn.clone())
    }
}

fn level(audio: &PcmHandoff) -> (u64, u8) {
    let samples = audio.samples();
    let ms = samples.len() as u64 * 1_000 / SAMPLE_RATE_HZ;
    let peak = samples
        .iter()
        .map(|s| i32::from(*s).unsigned_abs())
        .max()
        .unwrap_or(0);
    (ms, (u64::from(peak) * 100 / 32_768).min(100) as u8)
}

pub(crate) struct TapStt<S> {
    inner: S,
    cell: LastTurnCell,
}

impl<S> TapStt<S> {
    pub(crate) fn new(inner: S, cell: LastTurnCell) -> Self {
        Self { inner, cell }
    }
}

impl<S: SttProvider> SttProvider for TapStt<S> {
    fn transcribe(&mut self, audio: &mut PcmHandoff) -> SttReply {
        // Read the level before the call: the driver zeroes the buffer afterwards.
        let (ms, peak) = level(audio);
        let started = Instant::now();
        let reply = self.inner.transcribe(audio);
        let took = started.elapsed().as_millis() as u64;
        self.cell.write(|t| {
            t.mic_ms = Some(ms);
            t.peak_pct = Some(peak);
            t.stt_ms = Some(took);
            if let SttReply::Transcript(text) = &reply {
                t.transcript = Some(text.text().trim().to_owned());
            }
        });
        reply
    }

    fn warm(&mut self) -> Option<kohbor_voice::stt::Warmth> {
        self.inner.warm()
    }

    fn cool(&mut self) {
        self.inner.cool();
    }
}

pub(crate) struct TapAnswer<A> {
    inner: A,
    cell: LastTurnCell,
}

impl<A> TapAnswer<A> {
    pub(crate) fn new(inner: A, cell: LastTurnCell) -> Self {
        Self { inner, cell }
    }
}

impl<A: AnswerProvider> AnswerProvider for TapAnswer<A> {
    fn answer(&mut self, question: &Transcript, abort: &dyn Fn() -> bool) -> AnswerReply {
        let started = Instant::now();
        let reply = self.inner.answer(question, abort);
        let took = started.elapsed().as_millis() as u64;
        self.cell.write(|t| {
            t.answer_ms = Some(took);
            if let AnswerReply::Answer(text) = &reply {
                t.answer = Some(text.clauses().join(" "));
            }
        });
        reply
    }
}

pub(crate) struct TapTts<T> {
    inner: T,
    cell: LastTurnCell,
    live: Option<super::live::LiveTrace>,
}

impl<T> TapTts<T> {
    pub(crate) fn new(inner: T, cell: LastTurnCell) -> Self {
        Self {
            inner,
            cell,
            live: None,
        }
    }

    /// Also tell the HUD's event ring when the first audible clause of a turn is ready.
    pub(crate) fn with_live(mut self, live: super::live::LiveTrace) -> Self {
        self.live = Some(live);
        self
    }
}

impl<T: TtsProvider> TtsProvider for TapTts<T> {
    fn readiness(&self) -> TtsReadiness {
        self.inner.readiness()
    }

    fn synthesize(&mut self, clause: &str, language: &str, abort: &dyn Fn() -> bool) -> TtsReply {
        let started = Instant::now();
        let reply = self.inner.synthesize(clause, language, abort);
        if matches!(reply, TtsReply::Clause(_)) {
            if let Some(live) = &self.live {
                live.record_tts_first_audio();
            }
            let took = started.elapsed().as_millis() as u64;
            self.cell.write(|t| {
                t.tts_first_audio_ms.get_or_insert(took);
            });
        }
        reply
    }

    fn warm(&mut self) -> Option<kohbor_voice::stt::Warmth> {
        self.inner.warm()
    }

    fn cool(&mut self) {
        self.inner.cool();
    }
}

/// Demo mode as the rest of the app reads it: `KOHBOR_DEMO=1`, and only in builds that carry the
/// demo code (debug or the `demo` feature); a plain release build never enables it.
pub(crate) fn demo_mode() -> bool {
    #[cfg(any(feature = "demo", debug_assertions))]
    {
        let value = std::env::var("KOHBOR_DEMO").ok();
        crate::demo::demo_enabled(value.as_deref())
    }
    #[cfg(not(any(feature = "demo", debug_assertions)))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kohbor_voice::answer::AnswerText;
    use kohbor_voice::pcm::PcmHandoff;

    const SECRET: &str = "ZZTRANSCRIPTSECRETZZ";

    /// A fake device that yields the given samples once.
    struct Fake(Vec<i16>);
    impl kohbor_voice::pcm::CaptureDevice for Fake {
        fn poll_open(&mut self) -> kohbor_voice::pcm::OpenPoll {
            kohbor_voice::pcm::OpenPoll::Ready
        }
        fn read(&mut self, out: &mut [i16]) -> usize {
            let n = self.0.len().min(out.len());
            out[..n].copy_from_slice(&self.0[..n]);
            self.0.drain(..n);
            n
        }
        fn close(&mut self) {}
    }

    fn handoff(samples: Vec<i16>) -> PcmHandoff {
        let mut capture = kohbor_voice::pcm::PcmCapture::new(Fake(samples), 0);
        capture.poll_open(0).unwrap();
        capture.pump();
        capture.finish()
    }

    struct Stt(Option<&'static str>);
    impl SttProvider for Stt {
        fn transcribe(&mut self, _: &mut PcmHandoff) -> SttReply {
            match self.0 {
                Some(text) => SttReply::Transcript(Transcript::new(text.to_owned())),
                None => SttReply::State(kohbor_voice::stt::SttState::Unavailable),
            }
        }
    }

    #[test]
    fn a_disabled_cell_records_nothing_and_shows_nothing() {
        let cell = LastTurnCell::disabled();
        cell.begin_turn();
        cell.write(|t| t.transcript = Some(SECRET.to_owned()));
        assert_eq!(cell.snapshot(), None);
    }

    #[test]
    fn an_enabled_cell_is_empty_until_a_turn_starts_and_each_turn_overwrites() {
        let cell = LastTurnCell::new(true);
        assert_eq!(cell.snapshot(), None);
        cell.begin_turn();
        cell.write(|t| t.transcript = Some("one".to_owned()));
        assert_eq!(cell.snapshot().unwrap().transcript.as_deref(), Some("one"));
        cell.begin_turn();
        assert_eq!(cell.snapshot().unwrap(), LastTurn::default());
    }

    #[test]
    fn the_stt_tap_records_level_duration_and_text_but_not_in_debug() {
        let cell = LastTurnCell::new(true);
        let mut stt = TapStt::new(Stt(Some("  hello  ")), cell.clone());
        // 0.5 s at 16 kHz with a half-scale peak.
        let mut samples = vec![0i16; 8_000];
        samples[10] = 16_384;
        let mut pcm = handoff(samples);
        let _ = stt.transcribe(&mut pcm);
        let turn = cell.snapshot().unwrap();
        assert_eq!(turn.mic_ms, Some(500));
        assert_eq!(turn.peak_pct, Some(50));
        assert_eq!(turn.transcript.as_deref(), Some("hello"));
        assert!(turn.stt_ms.is_some());
        let mut pcm = handoff(vec![0; 16_000]);
        let _ = TapStt::new(Stt(Some(SECRET)), cell.clone()).transcribe(&mut pcm);
        assert!(!format!("{:?}", cell.snapshot().unwrap()).contains(SECRET));
    }

    #[test]
    fn a_failed_stt_keeps_the_audio_figures_with_no_transcript() {
        let cell = LastTurnCell::new(true);
        let mut pcm = handoff(vec![0; 32_000]);
        let _ = TapStt::new(Stt(None), cell.clone()).transcribe(&mut pcm);
        let turn = cell.snapshot().unwrap();
        assert_eq!((turn.mic_ms, turn.peak_pct), (Some(2_000), Some(0)));
        assert_eq!(turn.transcript, None);
    }

    struct Ans;
    impl AnswerProvider for Ans {
        fn answer(&mut self, _: &Transcript, _: &dyn Fn() -> bool) -> AnswerReply {
            AnswerReply::Answer(AnswerText::new(
                "th".to_owned(),
                vec!["a.".to_owned(), "b.".to_owned()],
            ))
        }
    }

    #[test]
    fn the_answer_tap_joins_clauses_and_times_the_call() {
        let cell = LastTurnCell::new(true);
        let mut tap = TapAnswer::new(Ans, cell.clone());
        let _ = tap.answer(&Transcript::new("q".to_owned()), &|| false);
        let turn = cell.snapshot().unwrap();
        assert_eq!(turn.answer.as_deref(), Some("a. b."));
        assert!(turn.answer_ms.is_some());
    }

    struct Tts;
    impl TtsProvider for Tts {
        fn readiness(&self) -> TtsReadiness {
            TtsReadiness::Ready
        }
        fn synthesize(&mut self, _: &str, _: &str, _: &dyn Fn() -> bool) -> TtsReply {
            TtsReply::Clause(kohbor_voice::tts::PcmClause {
                sample_rate: 16_000,
                samples: vec![1],
            })
        }
    }

    #[test]
    fn the_tts_tap_keeps_only_the_first_clause_time() {
        let cell = LastTurnCell::new(true);
        let mut tap = TapTts::new(Tts, cell.clone());
        let _ = tap.synthesize("x", "th", &|| false);
        cell.write(|t| t.tts_first_audio_ms = Some(7));
        let _ = tap.synthesize("y", "th", &|| false);
        assert_eq!(cell.snapshot().unwrap().tts_first_audio_ms, Some(7));
    }

    #[test]
    fn the_tts_tap_tells_the_live_ring_once_per_turn_and_works_when_the_cell_is_disabled() {
        use crate::voice::live::{LiveEvent, LiveTrace};
        use crate::voice::worker::VoiceEvent;
        let live = LiveTrace::new(std::sync::Arc::new(|| 0));
        let mut tap = TapTts::new(Tts, LastTurnCell::disabled()).with_live(live.clone());
        live.observe(&VoiceEvent::Preparing);
        let _ = tap.synthesize("x", "th", &|| false);
        let _ = tap.synthesize("y", "th", &|| false);
        let count = live
            .snapshot(true)
            .events
            .iter()
            .filter(|e| e.event == LiveEvent::TtsFirstAudio)
            .count();
        assert_eq!(count, 1);
    }
}

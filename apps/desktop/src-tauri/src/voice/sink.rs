//! TTS output (slice S6; VOICE-003/006). Turns synthesized clauses into 48 kHz mono PCM for the
//! Voice lane of the audio engine. Nothing is written to disk, no clause text reaches this module
//! (only PCM and a generation), and volume is not applied here: the engine's single sink already
//! carries the master volume, so speech follows the existing output volume by construction.
//!
//! Cut-off: `ClauseTx::cancel` is an atomic bump plus an unpark in the engine (never blocks,
//! never queues behind other work); the host calls it on every new press. Higher-priority audio
//! is handled by the owner (an announcer or critical clip preempts a Voice playback) and the
//! engine reports it through `take_preempt`, which the worker turns into the pipeline's
//! `preempt` so synthesis stops too.
#![allow(dead_code)] // reached through the host

use kohbor_audio::pcm::Pcm;
use kohbor_voice::tts::{AudioPriority, ClauseSink, PcmClause};
use kohbor_voice::turn::Generation;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// The engine output rate (`kohbor_audio::pcm::Pcm` is 48 kHz mono i16).
pub(crate) const OUTPUT_RATE: u32 = 48_000;
/// Placeholder bound on one resampled clause (20 s); the TTS protocol caps a clause at 15 s.
pub(crate) const MAX_OUTPUT_SAMPLES: usize = OUTPUT_RATE as usize * 20;
/// Accepted input rates, as in the TTS sidecar protocol.
const MIN_RATE: u32 = 8_000;
const MAX_RATE: u32 = 48_000;

/// Linear resampler, in-tree and dependency free. Placeholder quality (owner decision: a better
/// filter later); exact for integer ratios such as Kokoro 24 kHz to 48 kHz.
pub(crate) fn resample_to_output(samples: &[i16], rate: u32) -> Option<Vec<i16>> {
    if samples.is_empty() || !(MIN_RATE..=MAX_RATE).contains(&rate) {
        return None;
    }
    let out_len = (samples.len() as u64 * OUTPUT_RATE as u64).div_ceil(rate as u64) as usize;
    if out_len > MAX_OUTPUT_SAMPLES {
        return None;
    }
    let last = samples.len() - 1;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let num = i as u64 * rate as u64;
        let j = (num / OUTPUT_RATE as u64) as usize;
        let frac = (num % OUTPUT_RATE as u64) as i64;
        let a = samples[j.min(last)] as i64;
        let b = samples[(j + 1).min(last)] as i64;
        out.push((a + (b - a) * frac / OUTPUT_RATE as i64) as i16);
    }
    Some(out)
}

/// Preemption code from the engine (0 none, 1 announcer-level, 2 critical).
pub(crate) fn preempt_priority(code: u8) -> Option<AudioPriority> {
    match code {
        1 => Some(AudioPriority::Announcer),
        2 => Some(AudioPriority::Critical),
        _ => None,
    }
}

/// The engine side of the output, behind a seam so tests never touch a device.
pub(crate) trait ClauseTx: Send + Sync {
    /// Offer one clause. False when the engine could not take it (lane full, shutting down).
    fn clause(&self, generation: u64, pcm: Pcm) -> bool;
    /// Cut current and queued speech. Non-blocking.
    fn cancel(&self);
    /// Take (and clear) the engine's "voice was preempted" code.
    fn take_preempt(&self) -> u8;
}

impl ClauseTx for crate::audio::lanes::EngineTx {
    fn clause(&self, generation: u64, pcm: Pcm) -> bool {
        self.control(crate::audio::lanes::Control::VoiceClause { generation, pcm })
            .is_ok()
    }
    fn cancel(&self) {
        self.cancel_voice();
    }
    fn take_preempt(&self) -> u8 {
        self.take_voice_preempt()
    }
}

pub(crate) struct EngineClauseSink {
    tx: Arc<dyn ClauseTx>,
    dropped: Arc<AtomicU64>,
}

impl EngineClauseSink {
    pub(crate) fn new(tx: Arc<dyn ClauseTx>) -> Self {
        Self {
            tx,
            dropped: Arc::new(AtomicU64::new(0)),
        }
    }
    pub(crate) fn dropped(&self) -> Arc<AtomicU64> {
        self.dropped.clone()
    }
}

impl ClauseSink for EngineClauseSink {
    fn push(&mut self, generation: Generation, clause: PcmClause) {
        let accepted = resample_to_output(&clause.samples, clause.sample_rate)
            .map(|v| Pcm::from(v.into_boxed_slice()))
            .is_some_and(|pcm| self.tx.clause(generation.0, pcm));
        if !accepted {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeTx {
        clauses: Mutex<Vec<(u64, usize)>>,
        cancels: std::sync::atomic::AtomicU32,
        refuse: std::sync::atomic::AtomicBool,
    }
    impl ClauseTx for FakeTx {
        fn clause(&self, generation: u64, pcm: Pcm) -> bool {
            if self.refuse.load(Ordering::SeqCst) {
                return false;
            }
            self.clauses.lock().unwrap().push((generation, pcm.len()));
            true
        }
        fn cancel(&self) {
            self.cancels.fetch_add(1, Ordering::SeqCst);
        }
        fn take_preempt(&self) -> u8 {
            0
        }
    }

    #[test]
    fn resampling_is_exact_for_the_integer_ratio_and_bounded_otherwise() {
        assert_eq!(
            resample_to_output(&[0, 100], 24_000),
            Some(vec![0, 50, 100, 100])
        );
        assert_eq!(resample_to_output(&[1, 2, 3], 48_000), Some(vec![1, 2, 3]));
        let out = resample_to_output(&vec![7; 22_050], 22_050).unwrap();
        assert_eq!(out.len(), 48_000);
        assert!(out.iter().all(|s| *s == 7));
        assert_eq!(resample_to_output(&[], 24_000), None);
        assert_eq!(resample_to_output(&[1], 7_999), None);
        assert_eq!(resample_to_output(&[1], 48_001), None);
        assert_eq!(resample_to_output(&vec![0; 8_000 * 21], 8_000), None);
    }

    #[test]
    fn clauses_reach_the_engine_with_their_generation_and_failures_are_counted() {
        let tx = Arc::new(FakeTx::default());
        let mut sink = EngineClauseSink::new(tx.clone());
        let dropped = sink.dropped();
        let clause = |rate| PcmClause {
            sample_rate: rate,
            samples: vec![1; 100],
        };
        sink.push(Generation(4), clause(24_000));
        assert_eq!(*tx.clauses.lock().unwrap(), vec![(4, 200)]);
        sink.push(Generation(4), clause(3_000)); // bad rate
        tx.refuse.store(true, Ordering::SeqCst);
        sink.push(Generation(4), clause(24_000)); // lane full
        assert_eq!(dropped.load(Ordering::Relaxed), 2);
        assert_eq!(tx.clauses.lock().unwrap().len(), 1);
    }

    #[test]
    fn preempt_codes_map_to_priorities() {
        assert_eq!(preempt_priority(0), None);
        assert_eq!(preempt_priority(1), Some(AudioPriority::Announcer));
        assert_eq!(preempt_priority(2), Some(AudioPriority::Critical));
        assert_eq!(preempt_priority(9), None);
    }
}

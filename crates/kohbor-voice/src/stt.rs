//! STT provider port (VOICE-004/005/007). Pure logic: no engine, device, network or clock.
//!
//! The port takes the bounded PCM handoff, always zeroes it after the call whatever the outcome
//! (DEC-VOICE-BUFFER safe interim), and reports a typed state. There is no cloud fallback
//! (VOICE-005). Nothing here stores a transcript or audio: the driver keeps counters only.

use crate::pcm::PcmHandoff;
use crate::turn::{EndReason, Generation};
use crate::Millis;
use std::fmt;

/// Device or permission failure, kept distinct from the other states (VOICE-007).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceError {
    Missing,
    PermissionDenied,
}

/// The states VOICE-007 distinguishes, plus unavailable (VOICE-005 acceptance).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SttState {
    /// Model cold or loading; not a failure of the model itself.
    Preparing,
    MissingModel,
    Device(DeviceError),
    Timeout,
    /// No local STT provider is available (the default stub).
    Unavailable,
}

impl SttState {
    /// Closed turn-end reason, only where one exists unambiguously in `EndReason`.
    pub fn end_reason(self) -> Option<EndReason> {
        match self {
            SttState::MissingModel => Some(EndReason::ModelMissing),
            SttState::Device(DeviceError::Missing) => Some(EndReason::DeviceMissing),
            SttState::Device(DeviceError::PermissionDenied) => Some(EndReason::PermissionDenied),
            SttState::Preparing | SttState::Timeout | SttState::Unavailable => None,
        }
    }
}

/// Recognised text. Debug is redacted, there is no Display or Clone, and the bytes are zeroed on drop.
pub struct Transcript(String);

impl Transcript {
    pub fn new(text: String) -> Self {
        Transcript(text)
    }

    pub fn text(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Transcript {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Transcript(<redacted>)")
    }
}

impl Drop for Transcript {
    fn drop(&mut self) {
        let mut bytes = std::mem::take(&mut self.0).into_bytes();
        for b in bytes.iter_mut() {
            // SAFETY: `b` is a valid, aligned, exclusive reference.
            unsafe { std::ptr::write_volatile(b, 0) };
        }
    }
}

/// What a runner returns.
#[derive(Debug)]
pub enum SttReply {
    Transcript(Transcript),
    State(SttState),
}

/// How far a provider's model has come, as learned by a warm-up. Closed; no text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warmth {
    /// The model answered a silent request: the next turn does not wait for a load.
    Ready,
    /// The process is up and the model is still loading; ask again later.
    Loading,
    /// The provider could not start or answered with a terminal state; no process is left.
    Failed,
}

/// The port. `audio` is lent for the call only; a provider must not keep it.
pub trait SttProvider {
    fn transcribe(&mut self, audio: &mut PcmHandoff) -> SttReply;

    /// Start the provider and learn whether its model is loaded, WITHOUT any audio device: only a
    /// silent request is sent. `None`: this provider has nothing to warm (the default).
    fn warm(&mut self) -> Option<Warmth> {
        None
    }

    /// Release what `warm` started (stop the process). Idempotent; the default does nothing.
    fn cool(&mut self) {}
}

/// Default provider: reports unavailable and zeroes the buffer (DEC-VOICE-BUFFER safe interim).
#[derive(Clone, Copy, Debug, Default)]
pub struct UnavailableStt;

impl SttProvider for UnavailableStt {
    fn transcribe(&mut self, audio: &mut PcmHandoff) -> SttReply {
        audio.zeroize();
        SttReply::State(SttState::Unavailable)
    }
}

/// No default: the timeout value is not in requirement text (see NOTES.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SttConfig {
    pub timeout_ms: Millis,
}

/// Counters only. Failed, rejected and cancelled turns are counted too (VOICE-007 failure text).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SttStats {
    /// Every turn that reached the provider, whatever happened to it.
    pub turns: u64,
    pub completed: u64,
    /// Superseded or cancelled before the result was used; the late result was dropped.
    pub cancelled: u64,
    pub preparing: u64,
    pub missing_model: u64,
    pub device_missing: u64,
    pub permission_denied: u64,
    pub timeout: u64,
    pub unavailable: u64,
    /// Sum and maximum latency over all `turns`, successes and failures alike.
    pub latency_total_ms: u64,
    pub latency_max_ms: u64,
}

impl SttStats {
    pub fn failed(&self) -> u64 {
        self.preparing
            + self.missing_model
            + self.device_missing
            + self.permission_denied
            + self.timeout
            + self.unavailable
    }
}

/// The provider call has happened and the audio is already zeroed; the result awaits fencing.
pub struct SttCall {
    generation: Generation,
    started: Millis,
    reply: SttReply,
}

impl fmt::Debug for SttCall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SttCall")
            .field("generation", &self.generation)
            .field("started", &self.started)
            .field("reply", &"<redacted>")
            .finish()
    }
}

#[derive(Debug)]
pub enum SttOutcome {
    Transcript(Transcript),
    Failed(SttState),
    /// The turn is no longer current; the late result was discarded unread.
    Dropped,
}

pub struct SttDriver<P: SttProvider> {
    provider: P,
    config: SttConfig,
    stats: SttStats,
}

impl<P: SttProvider> fmt::Debug for SttDriver<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SttDriver")
            .field("config", &self.config)
            .field("stats", &self.stats)
            .finish()
    }
}

/// Zeroes the handoff when dropped, so a panicking runner cannot leave audio behind.
struct ZeroGuard<'a>(&'a mut PcmHandoff);

impl Drop for ZeroGuard<'_> {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl<P: SttProvider> SttDriver<P> {
    pub fn new(provider: P, config: SttConfig) -> Self {
        Self::with_stats(provider, config, SttStats::default())
    }

    pub fn with_stats(provider: P, config: SttConfig, stats: SttStats) -> Self {
        Self {
            provider,
            config,
            stats,
        }
    }

    pub fn config(&self) -> SttConfig {
        self.config
    }

    pub fn stats(&self) -> SttStats {
        self.stats
    }

    /// Warm the provider (see `SttProvider::warm`). Touches no device and no turn.
    pub fn warm(&mut self) -> Option<Warmth> {
        self.provider.warm()
    }

    /// Release the provider's process (see `SttProvider::cool`).
    pub fn cool(&mut self) {
        self.provider.cool();
    }

    /// Run the provider on the handoff, then zero it whatever happened (also on panic).
    pub fn transcribe(
        &mut self,
        generation: Generation,
        audio: &mut PcmHandoff,
        now: Millis,
    ) -> SttCall {
        let guard = ZeroGuard(audio);
        let reply = self.provider.transcribe(guard.0);
        drop(guard);
        SttCall {
            generation,
            started: now,
            reply,
        }
    }

    /// Fence and account the result. `current` is the turn machine's active generation; a call
    /// for any other generation is dropped (VOICE-003). Elapsed time at or over the configured
    /// timeout turns even a late transcript into `Timeout` and discards the text.
    pub fn complete(
        &mut self,
        call: SttCall,
        now: Millis,
        current: Option<Generation>,
    ) -> SttOutcome {
        let latency = now.saturating_sub(call.started);
        self.stats.turns += 1;
        self.stats.latency_total_ms += latency;
        self.stats.latency_max_ms = self.stats.latency_max_ms.max(latency);
        if current != Some(call.generation) {
            self.stats.cancelled += 1;
            return SttOutcome::Dropped;
        }
        let reply = if latency >= self.config.timeout_ms {
            SttReply::State(SttState::Timeout)
        } else {
            call.reply
        };
        match reply {
            SttReply::Transcript(t) => {
                self.stats.completed += 1;
                SttOutcome::Transcript(t)
            }
            SttReply::State(s) => {
                match s {
                    SttState::Preparing => self.stats.preparing += 1,
                    SttState::MissingModel => self.stats.missing_model += 1,
                    SttState::Device(DeviceError::Missing) => self.stats.device_missing += 1,
                    SttState::Device(DeviceError::PermissionDenied) => {
                        self.stats.permission_denied += 1
                    }
                    SttState::Timeout => self.stats.timeout += 1,
                    SttState::Unavailable => self.stats.unavailable += 1,
                }
                SttOutcome::Failed(s)
            }
        }
    }
}

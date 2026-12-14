//! Pure voice logic for M5: the fenced turn state machine (VOICE-003) and the bounded transient
//! PCM buffer behind a device trait (VOICE-004). No audio device, no network, no model, no clock:
//! every method takes the monotonic time as an argument.

pub mod answer;
pub mod carry_tags;
pub mod hero_aliases;
pub mod intent;
pub mod ollama;
pub mod pcm;
pub mod pipeline;
pub mod sidecar;
pub mod stt;
pub mod tts;
pub mod tts_sidecar;
pub mod turn;

/// Monotonic milliseconds supplied by the caller.
pub type Millis = u64;

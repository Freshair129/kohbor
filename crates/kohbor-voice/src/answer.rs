//! Answer provider port (VOICE-005/007). Pure logic: no model, network or clock.
//!
//! The port turns a recognised question into an answer to speak. It is local-only by contract:
//! nothing in this crate sends a question anywhere, there is no cloud variant and no fallback
//! (VOICE-005 text: until DEC-VOICE-CLOUD closes, the only path that runs is local). The real
//! answer model is DEC-MODELS and out of scope; the default provider reports unavailable.
//! Answer text is never printed (Debug is redacted) and its bytes are zeroed on drop.

use crate::stt::Transcript;
use std::fmt;

/// The states an answer provider can report. There is no device state: an answer model owns no
/// capture or playback device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnswerState {
    /// Model cold or loading; not a failure of the model itself.
    Preparing,
    MissingModel,
    Timeout,
    /// No local answer provider is available (the default stub).
    Unavailable,
}

/// Overwrite a string's bytes with zeros in a way the optimizer may not elide, then drop it.
pub(crate) fn zero_string(s: String) {
    let mut bytes = s.into_bytes();
    for b in bytes.iter_mut() {
        // SAFETY: `b` is a valid, aligned, exclusive reference.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
}

/// An answer already split into clauses by the provider (the clause split is not specified, see
/// NOTES.md). Debug is redacted, there is no Display or Clone, and the bytes are zeroed on drop.
pub struct AnswerText {
    language: String,
    clauses: Vec<String>,
}

impl AnswerText {
    pub fn new(language: String, clauses: Vec<String>) -> Self {
        Self { language, clauses }
    }

    pub fn clause_count(&self) -> usize {
        self.clauses.len()
    }

    /// Language tag chosen by the provider ("th" or "en" for the local model provider).
    pub fn language(&self) -> &str {
        &self.language
    }

    /// The clauses, by reference. Never printed by this crate; the caller must not log them.
    pub fn clauses(&self) -> &[String] {
        &self.clauses
    }

    /// Move the contents out (for the TTS request). The caller owns zeroing them afterwards.
    pub(crate) fn take_parts(&mut self) -> (String, Vec<String>) {
        (
            std::mem::take(&mut self.language),
            std::mem::take(&mut self.clauses),
        )
    }
}

impl fmt::Debug for AnswerText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AnswerText")
            .field("clauses", &self.clauses.len())
            .field("text", &"<redacted>")
            .finish()
    }
}

impl Drop for AnswerText {
    fn drop(&mut self) {
        for c in self.clauses.drain(..) {
            zero_string(c);
        }
        zero_string(std::mem::take(&mut self.language));
    }
}

/// What a provider returns.
#[derive(Debug)]
pub enum AnswerReply {
    Answer(AnswerText),
    State(AnswerState),
}

/// The port. `question` is lent for the call only; a provider must not keep it. `abort` turns
/// true when the turn is no longer current; a provider with no abort support just finishes and
/// the pipeline drops the result. A provider must be local: no network access.
pub trait AnswerProvider {
    fn answer(&mut self, question: &Transcript, abort: &dyn Fn() -> bool) -> AnswerReply;
}

/// Default provider: reports unavailable (the real model is DEC-MODELS, out of scope).
#[derive(Clone, Copy, Debug, Default)]
pub struct UnavailableAnswer;

impl AnswerProvider for UnavailableAnswer {
    fn answer(&mut self, _: &Transcript, _: &dyn Fn() -> bool) -> AnswerReply {
        AnswerReply::State(AnswerState::Unavailable)
    }
}

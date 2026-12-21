//! Voice host wiring skeleton (slice S1). State only: no thread, no device, no network and
//! no hotkey. Later slices add the worker, capture and sidecars.

pub(crate) mod answer;
pub(crate) mod answer_filter;
pub(crate) mod config;
pub(crate) mod earcons;
pub(crate) mod host;
pub(crate) mod intent_answer;
pub(crate) mod intent_wire;
pub(crate) mod last_turn;
pub(crate) mod launcher;
pub(crate) mod live;
pub(crate) mod live_context;
pub(crate) mod manual_advice;
pub(crate) mod ring;
pub(crate) mod sink;
pub(crate) mod worker;

use kohbor_voice::pipeline::ConsentState;

/// Host-level voice state. Only `Off` exists until the worker slice lands.
#[allow(dead_code)] // wired into the app state in a later slice
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VoiceHostState {
    Off,
}

/// Owns the voice host state. It starts no thread and opens no device.
#[allow(dead_code)] // wired into the app state in a later slice
#[derive(Debug)]
pub(crate) struct VoiceService {
    state: VoiceHostState,
    mic_opt_in: bool,
}

#[allow(dead_code)] // wired into the app state in a later slice
impl VoiceService {
    pub(crate) fn new() -> Self {
        Self {
            state: VoiceHostState::Off,
            mic_opt_in: false,
        }
    }

    pub(crate) fn state(&self) -> VoiceHostState {
        self.state
    }

    /// Mirror of the persisted `voice_mic_consent` setting; the only input to the opt-in.
    pub(crate) fn set_mic_opt_in(&mut self, enabled: bool) {
        self.mic_opt_in = enabled;
    }

    /// Sign-in and other consents are never folded into the microphone opt-in.
    pub(crate) fn consent(&self) -> ConsentState {
        ConsentState {
            mic_opt_in: self.mic_opt_in,
            account_signed_in: false,
            other_consent: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_service_is_off_and_never_grants_the_microphone() {
        let service = VoiceService::new();
        assert_eq!(service.state(), VoiceHostState::Off);
        let consent = service.consent();
        assert!(!consent.mic_enabled());
        assert!(!consent.account_signed_in);
        assert!(!consent.other_consent);
    }

    #[test]
    fn mic_opt_in_comes_only_from_the_persisted_setting() {
        let mut service = VoiceService::new();
        service.set_mic_opt_in(true);
        assert!(service.consent().mic_enabled());
        // Sign-in or another consent never flows into the microphone opt-in.
        assert!(!service.consent().account_signed_in);
        assert!(!service.consent().other_consent);
        service.set_mic_opt_in(false);
        assert!(!service.consent().mic_enabled());
    }
}

//! Maps what the GSI intake knows to the send gate of `kohbor-measure` (MEASURE-002).
//!
//! Fail closed: anything that is not clearly "no match running" or "match finished" holds the send.
//! `Idle` is reported only when the intake is listening, reports no phase, and the app has been up
//! long enough that a missing phase is believable (a match already running when the app starts has
//! not yet sent its first GSI payload).

use kohbor_gsi::admission::Phase;
use kohbor_measure::GamePhase;

use crate::intake::IntakeState;

/// After app start the phase is `Unknown` for this long, so a match that was already running is seen first.
pub(crate) const SETTLE_SECS: u64 = 90;

pub(crate) fn map_phase(state: &IntakeState, phase: Option<Phase>, uptime_secs: u64) -> GamePhase {
    // A phase the intake holds wins over everything else, even when the source looks stale.
    match phase {
        Some(Phase::Draft) => return GamePhase::Draft,
        Some(Phase::Pregame) => return GamePhase::Pregame,
        Some(Phase::Live) => return GamePhase::Live,
        Some(Phase::PostGame) => return GamePhase::PostMatch,
        None => {}
    }
    if !matches!(state, IntakeState::Listening) || uptime_secs < SETTLE_SECS {
        return GamePhase::Unknown;
    }
    GamePhase::Idle
}

/// The phase names of the support report (docs/data/support-ticket-fields.json).
pub(crate) fn phase_label(phase: GamePhase) -> &'static str {
    match phase {
        GamePhase::Idle => "idle",
        GamePhase::Draft => "draft",
        GamePhase::Pregame => "pregame",
        GamePhase::Live => "live",
        GamePhase::PostMatch => "postgame",
        GamePhase::Unknown => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_match_never_allows_a_send() {
        for (phase, expected) in [
            (Phase::Draft, GamePhase::Draft),
            (Phase::Pregame, GamePhase::Pregame),
            (Phase::Live, GamePhase::Live),
        ] {
            let got = map_phase(&IntakeState::Listening, Some(phase), 10_000);
            assert_eq!(got, expected);
            assert!(!got.allows_send());
        }
    }

    #[test]
    fn a_phase_wins_even_when_the_intake_is_not_listening_or_the_app_is_new() {
        let state = IntakeState::Unavailable("X");
        assert_eq!(map_phase(&state, Some(Phase::Live), 0), GamePhase::Live);
        assert_eq!(map_phase(&state, Some(Phase::Draft), 0), GamePhase::Draft);
    }

    #[test]
    fn a_finished_match_allows_a_send() {
        let got = map_phase(&IntakeState::Listening, Some(Phase::PostGame), 0);
        assert_eq!(got, GamePhase::PostMatch);
        assert!(got.allows_send());
    }

    #[test]
    fn no_phase_is_idle_only_when_listening_and_settled() {
        assert_eq!(
            map_phase(&IntakeState::Listening, None, SETTLE_SECS),
            GamePhase::Idle
        );
        assert_eq!(
            map_phase(&IntakeState::Listening, None, SETTLE_SECS - 1),
            GamePhase::Unknown
        );
        assert_eq!(
            map_phase(&IntakeState::NotConfigured("X"), None, 10_000),
            GamePhase::Unknown
        );
        assert_eq!(
            map_phase(&IntakeState::Unavailable("X"), None, 10_000),
            GamePhase::Unknown
        );
    }
}

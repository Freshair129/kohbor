//! Host wiring of the risk-admission evaluator (DEC-RISK-DETAIL, S6-4).
//!
//! DEC-RISK-DETAIL was decided on 2026-11-30 by Fable 5.2 at the owner's request and accepted by
//! the owner in chat on 2026-11-30. The M3 product configuration is gate B
//! (`PLAYER_RELATIVE_GATE = false`): the cue says "enemies missing as a group", shows no ETA and
//! makes no claim about the player. Gate A turns on only when a trusted own-position source is
//! admitted, as a recorded follow-up.
//!
//! Only an admitted `risk_alert` (the evaluator returned `admit` after all 15 gates) is critical for
//! the UI-008 map frame. The alert stays active until the first of: a correction
//! (`correction_would_admit`), `latch_cleared_silent`, an interrupted or non-valid capture tick, or
//! the group ageing past `COORD_MAX_AGE_MS` after its last member vanished.
//!
//! Inputs that exist today are fed as they are and nothing is filled in:
//! - the presence path gives anonymous counts only and no certified identity (VISION-003), so the
//!   evaluator receives no sightings and reports `no_group`;
//! - no trusted own map position exists, so `map_pos` is unknown;
//! - the own snapshot carries no pause flag and no kills/assists, so those stay unknown and the
//!   evaluator fails closed (`paused_or_unknown`, `kill_data_unknown`);
//! - critical media for `risk_alert` is not authorized (DEC-CRITICAL-MEDIA amendment), so
//!   `media_ready` is false.
//!
//! The owner approved the audible cue for testing in chat on 2026-11-30
//! (`AUDIBLE_MISSING_GANK_APPROVED = true`). `audible_decision` then returns `Play` only on a tick
//! where the evaluator itself admitted; with today's inputs it never does, so `AdmissionStep::audible`
//! stays `Silent` in a real match. This module never plays audio and nothing consumes `audible`:
//! the only audible test cue in the host is the count-based one in `risk_test_cue`, which does not
//! use this module and is not the gank detector.

use kohbor_capture::Coverage;
use kohbor_risk::admission::{
    audible_decision, AudibleDecision, EventKind, Gate, OwnState, Params, ProposedEvaluator,
    Sighting, Tick,
};

/// DEC-RISK-DETAIL (2026-11-30): the M3 product configuration is gate B. The evaluator default stays
/// gate A so the frozen fixtures do not change; the host sets B here, explicitly.
pub(crate) const M3_PLAYER_RELATIVE_GATE: bool = false;

/// The evaluator parameters for the M3 product: every adopted default, with gate B.
pub(crate) fn m3_params() -> Params {
    Params {
        player_relative_gate: M3_PLAYER_RELATIVE_GATE,
        ..Params::default()
    }
}

/// Own-player inputs as the host knows them. `None` is unknown, never a default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnInput {
    pub fresh: bool,
    pub in_match: bool,
    pub alive: bool,
    pub paused: Option<bool>,
    pub kills: Option<u32>,
    pub assists: Option<u32>,
}

/// One admission tick as the host can supply it today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdmissionInput {
    pub now_ms: u64,
    pub coverage: Coverage,
    pub own: Option<OwnInput>,
    pub media_ready: bool,
}

/// What one tick produced. `alert_active` is the only value that may make the map frame critical.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AdmissionStep {
    pub gate: Gate,
    /// A new admission happened on this tick.
    pub admitted: bool,
    /// A correction cleared the alert on this tick.
    pub revised: bool,
    /// The alert is admitted and has not been cleared.
    pub alert_active: bool,
    pub audible: AudibleDecision,
}

pub(crate) struct AdmissionGate {
    evaluator: ProposedEvaluator,
    active: bool,
}

impl AdmissionGate {
    pub(crate) fn new() -> Self {
        Self::with_params(m3_params())
    }

    pub(crate) fn with_params(params: Params) -> Self {
        Self {
            evaluator: ProposedEvaluator::new(params),
            active: false,
        }
    }

    pub(crate) fn tick(&mut self, input: &AdmissionInput) -> AdmissionStep {
        self.tick_with_sightings(input, Vec::new())
    }

    /// Feeds one tick. The host passes no sightings (no certified identity exists); tests pass
    /// certified sightings to exercise the gate-B path end to end.
    pub(crate) fn tick_with_sightings(
        &mut self,
        input: &AdmissionInput,
        sightings: Vec<Sighting>,
    ) -> AdmissionStep {
        let tick = Tick {
            t_ms: input.now_ms,
            coverage: input.coverage,
            own: input.own.as_ref().map(|own| OwnState {
                fresh: own.fresh,
                in_match: own.in_match,
                alive: own.alive,
                paused: own.paused,
                kills: own.kills,
                assists: own.assists,
                // No trusted own-position source exists (gate A switch condition).
                map_pos: None,
            }),
            media_ready: input.media_ready,
            sightings,
        };
        let output = self.evaluator.tick(&tick);
        let mut admitted = false;
        let mut revised = false;
        let mut cleared = false;
        for event in &output.events {
            match event.kind {
                EventKind::WouldAdmit => admitted = true,
                EventKind::CorrectionWouldAdmit => revised = true,
                EventKind::LatchClearedSilent => cleared = true,
            }
        }
        if revised || cleared || input.coverage != Coverage::Valid {
            self.active = false;
        }
        if admitted {
            self.active = true;
        }
        if self.active {
            let max_age = self.evaluator.params().coord_max_age_ms;
            let aged = match self.evaluator.latched_last_vanish_ms() {
                Some(vanish) => input.now_ms.saturating_sub(vanish) > max_age,
                // An empty latch or an unknown vanish time cannot keep a critical state.
                None => true,
            };
            if aged {
                self.active = false;
            }
        }
        AdmissionStep {
            gate: output.gate,
            admitted,
            revised,
            alert_active: self.active,
            audible: audible_decision(&output),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kohbor_risk::admission::{MapPos, Reason};

    fn own() -> OwnInput {
        OwnInput {
            fresh: true,
            in_match: true,
            alive: true,
            paused: Some(false),
            kills: Some(0),
            assists: Some(0),
        }
    }

    fn input(now_ms: u64, own: Option<OwnInput>) -> AdmissionInput {
        AdmissionInput {
            now_ms,
            coverage: Coverage::Valid,
            own,
            media_ready: true,
        }
    }

    fn seen(hero: &str, x: f64, y: f64) -> Sighting {
        Sighting {
            track: 1,
            hero: Some(hero.to_owned()),
            pos: MapPos { x, y },
        }
    }

    /// Last tick at which the two certified heroes are seen (their vanish time).
    const VANISH_MS: u64 = 1_000;
    const STEP_MS: u64 = 200;

    /// Two certified heroes move together (the gate-B fixture shape), then vanish together.
    fn group_sightings(t: u64) -> Vec<Sighting> {
        if t > VANISH_MS {
            return Vec::new();
        }
        let t = t as f64;
        vec![
            seen("a", 480.0, 300.0 + t / 40.0),
            seen("b", 520.0, 300.0 + t / 36.0),
        ]
    }

    fn run_group_vanish(gate: &mut AdmissionGate) -> Vec<(u64, AdmissionStep)> {
        let mut steps = Vec::new();
        let mut t = 0;
        while t <= 30_000 {
            steps.push((
                t,
                gate.tick_with_sightings(&input(t, Some(own())), group_sightings(t)),
            ));
            t += STEP_MS;
        }
        steps
    }

    #[test]
    // The owner-approval flag is a const by design; this test records its approved value.
    #[allow(clippy::assertions_on_constants)]
    fn m3_configuration_is_gate_b_and_the_owner_approval_is_recorded() {
        assert!(!m3_params().player_relative_gate);
        assert!(
            Params::default().player_relative_gate,
            "the evaluator default stays gate A"
        );
        // Owner instruction, chat 2026-11-30: enable the audible cue for testing.
        assert!(kohbor_risk::admission::AUDIBLE_MISSING_GANK_APPROVED);
    }

    #[test]
    fn todays_inputs_never_admit() {
        // Host inputs today: no sightings, no pause flag, no kill data, media not authorized.
        let mut gate = AdmissionGate::new();
        for step in 0..200u64 {
            let out = gate.tick(&AdmissionInput {
                now_ms: step * 250,
                coverage: Coverage::Valid,
                own: Some(OwnInput {
                    paused: None,
                    kills: None,
                    assists: None,
                    ..own()
                }),
                media_ready: false,
            });
            assert!(!out.admitted && !out.alert_active);
            assert!(matches!(out.gate, Gate::Blocked(_)));
            assert_eq!(out.audible, AudibleDecision::Silent);
        }
    }

    #[test]
    fn anonymous_presence_alone_is_no_group() {
        let mut gate = AdmissionGate::new();
        let mut last = None;
        for step in 0..80u64 {
            last = Some(gate.tick(&input(step * 250, Some(own()))));
        }
        let last = last.unwrap();
        assert_eq!(last.gate, Gate::Blocked(Reason::NoGroup));
        assert!(!last.alert_active);
    }

    #[test]
    fn missing_own_state_is_unknown_not_an_alert() {
        let mut gate = AdmissionGate::new();
        let out = gate.tick(&input(0, None));
        assert!(matches!(out.gate, Gate::Blocked(_)));
        assert!(!out.alert_active);
    }

    #[test]
    fn certified_group_vanish_admits_under_gate_b_and_ages_out() {
        let mut gate = AdmissionGate::new();
        let steps = run_group_vanish(&mut gate);
        let admitted: Vec<_> = steps.iter().filter(|(_, step)| step.admitted).collect();
        assert_eq!(admitted.len(), 1, "one admission for one group vanish");
        let (at, first) = admitted[0];
        assert!(first.alert_active);
        // With certified sightings (which the host cannot supply today) the evaluator admits and the
        // decision is `Play` on exactly that tick. Nothing in the host consumes it.
        assert_eq!(first.audible, AudibleDecision::Play);
        for (t, step) in &steps {
            if t != at {
                assert_eq!(
                    step.audible,
                    AudibleDecision::Silent,
                    "only the admission tick sounds ({t})"
                );
            }
        }
        // Active from the admission until COORD_MAX_AGE_MS after the last member vanished.
        for (t, step) in &steps {
            if t < at {
                assert!(
                    !step.alert_active,
                    "nothing is critical before the admission at {t}"
                );
            } else if t - VANISH_MS <= 15_000 {
                assert!(step.alert_active, "still active at {t}");
            } else {
                assert!(!step.alert_active, "aged out at {t}");
            }
        }
    }

    #[test]
    fn same_vanish_under_gate_a_is_blocked_without_own_position() {
        let mut gate = AdmissionGate::with_params(Params::default());
        let steps = run_group_vanish(&mut gate);
        assert!(steps
            .iter()
            .all(|(_, step)| !step.admitted && !step.alert_active));
        assert!(steps
            .iter()
            .any(|(_, step)| step.gate == Gate::Blocked(Reason::OwnPositionUnknown)));
    }

    #[test]
    fn interruption_clears_an_active_alert() {
        let mut probe = AdmissionGate::new();
        let steps = run_group_vanish(&mut probe);
        let at = steps
            .iter()
            .find(|(_, step)| step.admitted)
            .map(|(t, _)| *t)
            .unwrap();
        let mut gate = AdmissionGate::new();
        run_until(&mut gate, at);
        let stale = gate.tick(&AdmissionInput {
            coverage: Coverage::Stale,
            ..input(at + STEP_MS, Some(own()))
        });
        assert!(!stale.alert_active);
    }

    fn run_until(gate: &mut AdmissionGate, until: u64) {
        let mut t = 0;
        while t <= until {
            gate.tick_with_sightings(&input(t, Some(own())), group_sightings(t));
            t += STEP_MS;
        }
    }

    #[test]
    fn media_unready_blocks_the_admission_and_the_critical_state() {
        let mut gate = AdmissionGate::new();
        let mut t = 0;
        let mut any = false;
        while t <= 20_000 {
            let out = gate.tick_with_sightings(
                &AdmissionInput {
                    media_ready: false,
                    ..input(t, Some(own()))
                },
                group_sightings(t),
            );
            any |= out.admitted || out.alert_active;
            t += STEP_MS;
        }
        assert!(!any);
    }
}

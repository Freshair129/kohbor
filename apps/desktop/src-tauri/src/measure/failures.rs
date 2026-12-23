//! GSI and update failures (MEASURE-002): turns the host's own static error codes into `failure` events.
//!
//! The worker polls the states the app already keeps, so neither the intake nor the updater knows about
//! measurement. A code is reported once per run; a code outside this mapping is not reported.

use std::collections::HashSet;

use kohbor_measure::{Context, FailureArea, FailureReason, HealthData, HealthEvent, RecordOutcome};

use super::service::Service;

fn gsi_reason(code: &str) -> Option<FailureReason> {
    Some(match code {
        "GSI_SECRET_UNAVAILABLE" => FailureReason::GsiSecretUnavailable,
        "GSI_PORT_UNAVAILABLE" => FailureReason::GsiPortUnavailable,
        "GSI_PORT_EXHAUSTED" => FailureReason::GsiPortExhausted,
        "GSI_GAME_NOT_FOUND" => FailureReason::GsiGameNotFound,
        "GSI_CONFIG_WRITE_FAILED" => FailureReason::GsiConfigWriteFailed,
        "GSI_CONFIG_CONFLICT" => FailureReason::GsiConfigConflict,
        _ => return None,
    })
}

/// A match or a media job holding the update back is not a failure, so those codes are absent here.
fn update_reason(code: &str) -> Option<FailureReason> {
    Some(match code {
        crate::update::NETWORK => FailureReason::UpdateNetwork,
        crate::update::SIGNATURE => FailureReason::UpdateSignature,
        crate::update::BACKEND_UNAVAILABLE => FailureReason::UpdateBackendUnavailable,
        crate::update::BAD_RESPONSE => FailureReason::UpdateBadResponse,
        _ => return None,
    })
}

#[derive(Default)]
pub(super) struct Reporter {
    queued: HashSet<&'static str>,
}

impl Reporter {
    /// `gsi` is the intake's unavailable code, `update` the updater's failed code. A code is remembered only
    /// once it was queued, so a failure that is still there when the player switches the purpose on is sent.
    pub(super) fn observe(
        &mut self,
        service: &Service,
        context: &Context,
        gsi: Option<&str>,
        update: Option<&str>,
    ) {
        let found = [
            (FailureArea::GsiConnect, gsi.and_then(gsi_reason)),
            (FailureArea::Update, update.and_then(update_reason)),
        ];
        for (area, reason) in found {
            let Some(reason) = reason else { continue };
            if self.queued.contains(reason.as_str()) {
                continue;
            }
            let event = HealthEvent {
                context: context.clone(),
                data: HealthData::Failure { area, reason },
            };
            if service.record(&event) == RecordOutcome::Queued {
                self.queued.insert(reason.as_str());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_failure_codes_are_reported() {
        assert_eq!(
            gsi_reason("GSI_PORT_EXHAUSTED"),
            Some(FailureReason::GsiPortExhausted)
        );
        assert_eq!(gsi_reason("GSI_AUTH_REJECTED"), None);
        assert_eq!(gsi_reason("C:\\Users\\someone"), None);
        assert_eq!(
            update_reason(crate::update::SIGNATURE),
            Some(FailureReason::UpdateSignature)
        );
        for held in [crate::update::MATCH_ACTIVE, crate::update::MEDIA_BUSY] {
            assert_eq!(update_reason(held), None);
        }
    }
}

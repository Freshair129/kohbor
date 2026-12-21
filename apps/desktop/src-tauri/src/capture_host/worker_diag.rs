//! Stage-diagnostic request bookkeeping of the capture host worker. Moved out of `capture_host.rs` unchanged; the worker type and its fields stay there.

use super::*;

impl<S, C, A, R, E, H> CaptureHostWorker<S, C, A, R, E, H>
where
    S: FrameSource,
    C: CaptureAccess,
    A: FrameAnalyzer,
    R: RiskAccess,
    E: EventSink,
    H: FrameHeaderCodec,
{
    /// Arms the in-memory stage observer for the next ordinary Auto-find request (Lab only).
    #[cfg(feature = "lab")]
    #[allow(dead_code)]
    pub(crate) fn arm_stage_diagnostic(&mut self, now: Instant) {
        self.stage_diag_armed_at = Some(now);
    }

    #[cfg(feature = "lab")]
    #[allow(dead_code)]
    pub(crate) fn stage_report(&self) -> Option<&stage_diag::Report> {
        self.stage_diag.as_ref()
    }

    #[cfg(feature = "lab")]
    pub(super) fn diag_begin_request(&mut self) {
        let armed = self
            .stage_diag_armed_at
            .take()
            .is_some_and(|at| at.elapsed() <= Duration::from_secs(stage_diag::ARM_TTL_SECS));
        self.stage_diag = armed.then(stage_diag::Report::default);
    }

    #[cfg(feature = "lab")]
    pub(super) fn diag_request(&mut self, outcome: stage_diag::RequestOutcome) {
        if let Some(report) = self.stage_diag.as_mut() {
            report.request = Some(outcome);
            if outcome != stage_diag::RequestOutcome::Started {
                report.finished = true;
            }
        }
    }

    #[cfg(feature = "lab")]
    pub(super) fn diag_active(&self) -> bool {
        self.stage_diag
            .as_ref()
            .is_some_and(|report| !report.finished)
    }

    #[cfg(feature = "lab")]
    pub(super) fn diag_blocked(&mut self, blocked: stage_diag::Blocked) {
        if let Some(report) = self.stage_diag.as_mut().filter(|report| !report.finished) {
            report.last_blocked = Some(blocked);
        }
    }

    #[cfg(feature = "lab")]
    pub(super) fn diag_push(
        &mut self,
        outcome: stage_diag::AttemptOutcome,
        cv: Option<kohbor_minimap_cv::StageTrace>,
    ) {
        if let Some(report) = self.stage_diag.as_mut().filter(|report| !report.finished) {
            if report.attempts.len() < stage_diag::MAX_ATTEMPTS {
                report.attempts.push(stage_diag::Attempt { outcome, cv });
            }
        }
    }

    #[cfg(feature = "lab")]
    pub(super) fn diag_finish(&mut self, found: bool) {
        if let Some(report) = self.stage_diag.as_mut() {
            report.finished = true;
            report.found = found;
        }
    }
}

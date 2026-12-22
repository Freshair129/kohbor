//! Crop proposal search of the capture host worker. Moved out of `capture_host.rs` unchanged; the worker type and its fields stay there.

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
    /// The only call site of the proposer. Without the `lab` feature this is the original call.
    #[cfg(not(feature = "lab"))]
    fn run_proposer(&mut self, width: u32, height: u32, stride: u32) -> Option<FrameProposal> {
        self.proposer
            .propose(&self.proposal_buffer, width, height, stride)
    }

    #[cfg(feature = "lab")]
    fn run_proposer(&mut self, width: u32, height: u32, stride: u32) -> Option<FrameProposal> {
        if !self.diag_active() {
            return self
                .proposer
                .propose(&self.proposal_buffer, width, height, stride);
        }
        let mut trace = kohbor_minimap_cv::StageTrace::default();
        let proposal =
            self.proposer
                .propose_traced(&self.proposal_buffer, width, height, stride, &mut trace);
        let outcome = match proposal {
            None => stage_diag::AttemptOutcome::Cv(trace.terminal(false)),
            Some(found) if found.confidence_milli <= CROP_PROPOSAL_MIN_CONFIDENCE => {
                stage_diag::AttemptOutcome::ConfidenceRecheckFailed
            }
            Some(found) => match (self.proposal_search_rect, self.output) {
                (Some(search), Some(output))
                    if absolute_proposal(search, output, found).is_some() =>
                {
                    stage_diag::AttemptOutcome::Candidate
                }
                _ => stage_diag::AttemptOutcome::GeometryRejected,
            },
        };
        self.diag_push(outcome, Some(trace));
        proposal
    }

    pub(super) fn start_proposal_if_requested(&mut self) {
        if !self.config.take_proposal_request() {
            return;
        }
        #[cfg(feature = "lab")]
        self.diag_begin_request();
        let config = self.config.get();
        let Some(profile) = config.profile_rect.map(Rect::from) else {
            #[cfg(feature = "lab")]
            self.diag_request(stage_diag::RequestOutcome::NoProfile);
            self.config.set_proposal(None, ProposalStatus::NotFound);
            return;
        };
        let Some(output) = self.output.or_else(|| self.source.output()) else {
            #[cfg(feature = "lab")]
            self.diag_request(stage_diag::RequestOutcome::NoOutput);
            self.config.set_proposal(None, ProposalStatus::NotFound);
            return;
        };
        let Some(search) = inflated_search_rect(profile, output) else {
            #[cfg(feature = "lab")]
            self.diag_request(stage_diag::RequestOutcome::NoSearchRect);
            self.config.set_proposal(None, ProposalStatus::NotFound);
            return;
        };
        #[cfg(feature = "lab")]
        {
            self.diag_request(stage_diag::RequestOutcome::Started);
            if let Some(report) = self.stage_diag.as_mut() {
                report.output = Some((output.width, output.height));
                report.search = Some((search.x, search.y, search.width, search.height));
            }
        }
        self.proposal_search_rect = Some(search);
        self.proposal_frames_seen = 0;
        self.proposal_best = None;
    }

    pub(super) fn capture_proposal_frame(&mut self, now: Instant, now_ms: u64) {
        let command_generation = self.config.command_generation.load(Ordering::Acquire);
        if !game_phase_allows_capture(self.game_phase)
            || self.recalibration_pending
            || self.paused
            || self.user_invalidated
            || command_generation != self.command_generation
        {
            #[cfg(feature = "lab")]
            self.diag_blocked(stage_diag::Blocked::PhaseOrInvalidated);
            self.clear_frames();
            return;
        }
        if self.occlusion == Some(true) {
            #[cfg(feature = "lab")]
            self.diag_blocked(stage_diag::Blocked::Occluded);
            return;
        }
        let (Some(search_rect), Some(output)) = (self.proposal_search_rect, self.output) else {
            #[cfg(feature = "lab")]
            self.diag_blocked(stage_diag::Blocked::NoSearchRegion);
            return;
        };
        if self.proposal_frames_seen >= CROP_SEARCH_MAX_FRAMES {
            self.finish_proposal_search();
            return;
        }
        self.proposal_buffer.clear();
        self.proposal_frames_seen = self.proposal_frames_seen.saturating_add(1);
        let grab_started = Instant::now();
        let result = self
            .source
            .grab(search_rect, CAPTURE_TIMEOUT_MS, &mut self.proposal_buffer);
        let grab_finished = Instant::now();
        self.grab_duration.record(
            grab_finished,
            grab_finished.saturating_duration_since(grab_started),
        );
        if self.config.command_generation.load(Ordering::Acquire) != command_generation {
            #[cfg(feature = "lab")]
            self.diag_blocked(stage_diag::Blocked::PhaseOrInvalidated);
            self.clear_frames();
            return;
        }
        match result {
            Grab::Frame {
                width,
                height,
                stride,
                ..
            } => {
                let expected_len = usize::try_from(height)
                    .ok()
                    .and_then(|height| height.checked_mul(stride as usize));
                #[cfg(feature = "lab")]
                if !(width == search_rect.width
                    && height == search_rect.height
                    && stride == width.saturating_mul(4)
                    && expected_len == Some(self.proposal_buffer.len()))
                {
                    self.diag_push(stage_diag::AttemptOutcome::FrameShapeMismatch, None);
                }
                if width == search_rect.width
                    && height == search_rect.height
                    && stride == width.saturating_mul(4)
                    && expected_len == Some(self.proposal_buffer.len())
                {
                    self.record_grab(now);
                    self.retry.reset();
                    if let Some(proposal) = self.run_proposer(width, height, stride) {
                        if proposal.confidence_milli > CROP_PROPOSAL_MIN_CONFIDENCE {
                            if let Some(absolute) = absolute_proposal(search_rect, output, proposal)
                            {
                                let replace = self.proposal_best.is_none_or(|(_, confidence)| {
                                    confidence < proposal.confidence_milli
                                });
                                if replace {
                                    self.proposal_best =
                                        Some((absolute, proposal.confidence_milli));
                                }
                            }
                        }
                    }
                }
            }
            Grab::Timeout => {
                #[cfg(feature = "lab")]
                self.diag_push(stage_diag::AttemptOutcome::Timeout, None);
                self.grab_timeouts.record(now);
                if let Some(controller) = self.controller.as_mut() {
                    controller.record_cycle(now_ms, CycleOutcome::HealthyTimeout);
                }
            }
            Grab::AccessLost | Grab::Failed(_) => {
                #[cfg(feature = "lab")]
                {
                    self.diag_push(stage_diag::AttemptOutcome::AccessLost, None);
                    self.diag_finish(false);
                }
                self.config.set_proposal(None, ProposalStatus::NotFound);
                self.proposal_search_rect = None;
                if let Some(controller) = self.controller.as_mut() {
                    controller.record_cycle(now_ms, CycleOutcome::AccessLost);
                }
                self.close_source("proposal_capture_lost");
                self.schedule_retry(now);
                self.lost = true;
                self.phase_reason = Some("access_lost");
                self.clear_frames();
                return;
            }
        }
        if self.proposal_frames_seen >= CROP_SEARCH_MAX_FRAMES {
            self.finish_proposal_search();
        }
    }

    fn finish_proposal_search(&mut self) {
        let proposal = self.proposal_best.take().map(|(rect, _)| rect);
        let status = if proposal.is_some() {
            ProposalStatus::Found
        } else {
            ProposalStatus::NotFound
        };
        #[cfg(feature = "lab")]
        self.diag_finish(proposal.is_some());
        self.config.set_proposal(proposal, status);
        self.proposal_search_rect = None;
        self.proposal_frames_seen = 0;
    }

    pub(super) fn record_grab(&mut self, now: Instant) {
        self.capture_rate.record(now);
        self.grab_total = self.grab_total.saturating_add(1);
    }
}

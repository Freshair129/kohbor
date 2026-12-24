//! Frame, status and resource publishing and the capture phase of the capture host worker. Moved out of `capture_host.rs` unchanged; the worker type and its fields stay there.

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
    pub(super) fn clear_frames(&mut self) {
        self.latest_admitted.clear();
        self.consecutive_passes = 0;
    }

    pub(super) fn set_occlusion(&mut self, occlusion: Option<bool>) {
        if self.occlusion == occlusion {
            return;
        }
        self.occlusion = occlusion;
        let state = match occlusion {
            Some(true) => "occluded",
            Some(false) => "visible",
            None => "unknown",
        };
        crate::log_info!(
            "capture_host",
            "occlusion_changed",
            "capture occlusion state changed",
            state = state
        );
    }

    /// Occlusion scans are bounded to one call per 500 ms, including across crop and
    /// phase changes. A newly appearing occluder can remain unseen until that poll.
    pub(super) fn update_occlusion(&mut self, now: Instant) {
        let Some(rect) = self
            .profile_rect
            .filter(|_| self.unsupported_reason.is_none())
        else {
            self.set_occlusion(None);
            self.occlusion_rect = None;
            return;
        };
        if self.occlusion_rect != Some(rect) {
            // A result for an old crop says nothing about the new crop. Geometry
            // changes already start their own fresh calibration in refresh_capture_profile.
            self.occlusion_rect = Some(rect);
            self.set_occlusion(None);
        }
        if now < self.next_occlusion_check {
            return;
        }
        let was_occluded = self.occlusion == Some(true);
        let result = self.source.crop_occluded(rect);
        // Unknown never releases a known occlusion: only a definite Some(false) does.
        let occlusion = if was_occluded && result.is_none() {
            Some(true)
        } else {
            result
        };
        self.set_occlusion(occlusion);
        self.next_occlusion_check = now + OCCLUSION_INTERVAL;
        if was_occluded && self.occlusion != Some(true) {
            self.clear_frames();
            self.recalibration_pending = true;
            self.phase_reason = Some("calibrating");
        } else if self.occlusion == Some(true) {
            self.consecutive_passes = 0;
        }
    }

    pub(super) fn phase(&self, now_ms: u64) -> &'static str {
        let commands = self.config.invalidation_state();
        if !self.capture_enabled {
            return "unsupported";
        }
        if self.paused {
            return "paused";
        }
        if commands.invalidated {
            return "unsupported";
        }
        if !game_phase_allows_capture(self.game_phase) {
            return capture_phase_label(None);
        }
        if self.unsupported_reason.is_some() {
            return "unsupported";
        }
        if self.lost {
            return "lost";
        }
        if self.occlusion == Some(true) {
            return "stale";
        }
        if commands.generation != self.command_generation || self.recalibration_pending {
            return "calibrating";
        }
        if self.session_epoch.is_none() {
            return "unknown";
        }
        self.controller.as_ref().map_or("unknown", |controller| {
            capture_phase_label(Some(controller.phase(now_ms)))
        })
    }

    pub(super) fn phase_reason(&self, now_ms: u64) -> Option<&'static str> {
        let commands = self.config.invalidation_state();
        let calibrating = self.recalibration_pending
            || commands.generation != self.command_generation
            || self.controller.as_ref().is_none_or(|controller| {
                matches!(
                    controller.phase(now_ms),
                    CapturePhase::Calibrating | CapturePhase::RecalibrationNeeded
                )
            });
        resolve_phase_reason(PhaseReasonInputs {
            capture_enabled: self.capture_enabled,
            paused: self.paused,
            user_invalidated: commands.invalidated,
            waiting_for_game: !game_phase_allows_capture(self.game_phase),
            no_game_window: self.unsupported_reason == Some("no_game_window"),
            unsupported_reason: self.unsupported_reason,
            occluded: self.occlusion == Some(true),
            lost: self.lost,
            previous_reason: self.phase_reason,
            calibrating,
        })
    }

    pub(super) fn frame_age_ms(&self, now_ms: u64) -> Option<u64> {
        self.latest_admitted
            .read()
            .and_then(|frame| now_ms.checked_sub(frame.candidate.acquired_at_ms))
    }

    pub(super) fn publish_frame(&mut self, now: Instant, now_ms: u64) {
        let mut subscribers = lock(frame_subscribers());
        self.publish_frame_to(now, now_ms, &mut subscribers);
    }

    pub(super) fn publish_frame_to<Sink: FrameSink>(
        &mut self,
        now: Instant,
        now_ms: u64,
        subscribers: &mut Vec<Sink>,
    ) {
        if self.paused
            || !game_phase_allows_capture(self.game_phase)
            || self.occlusion == Some(true)
            || self.recalibration_pending
        {
            return;
        }
        let _invalidate_gate = lock(&FRAME_INVALIDATE_GATE);
        if self.user_invalidated {
            return;
        }
        let Some(frame) = self.latest_admitted.read() else {
            return;
        };
        if frame.candidate.command_generation
            != self.config.command_generation.load(Ordering::Acquire)
        {
            return;
        }
        let crop_visible = self
            .controller
            .as_ref()
            .is_some_and(CaptureAccess::crop_visible);
        send_frame(
            &frame,
            crop_visible,
            now,
            now_ms,
            &self.header_codec,
            &mut self.display,
            subscribers,
        );
    }

    pub(super) fn publish_status(&mut self, now: Instant, now_ms: u64) {
        let config = self.config.get();
        let phase = self.phase(now_ms);
        let phase_reason = self.phase_reason(now_ms);
        let mut payload = status_payload(
            phase,
            self.display.sent_rate.rate(now),
            self.frame_age_ms(now_ms),
            self.profile_name.as_deref(),
            self.controller.as_ref().and_then(CaptureAccess::generation),
        );
        payload["crop_confirmed"] = json!(config.crop_confirmed);
        payload["grab_fps"] = json!(self.capture_rate.rate(now));
        payload["grab_timeouts_per_s"] = json!(self.grab_timeouts.rate(now));
        payload["sent_total"] = json!(self.display.sent_total);
        payload["grab_total"] = json!(self.grab_total);
        payload["display_fps"] = json!(config.display_fps);
        payload["paused"] = json!(config.paused);
        payload["phase_reason"] = json!(phase_reason);
        payload["phase_detail"] = json!(self.phase_detail.as_deref());
        payload["grab_ms_mean"] = json!(self.grab_duration.mean_ms(now));
        payload["analysis_ms_mean"] = json!(self.analysis_duration.mean_ms(now));
        if self.last_logged_status != Some((phase, phase_reason)) {
            self.last_logged_status = Some((phase, phase_reason));
            crate::log_info!(
                "capture_host",
                "status_changed",
                "capture status changed",
                phase = phase,
                phase_reason = phase_reason
            );
        }
        if now.saturating_duration_since(self.last_info_summary) >= Duration::from_secs(30) {
            let stream = stream_counts(&lock(frame_subscribers()));
            crate::log_info!(
                "capture_host",
                "summary",
                "capture host 30 second summary",
                sent_fps = self.display.sent_rate.rate(now),
                grab_fps = self.capture_rate.rate(now),
                grab_ms_mean = self.grab_duration.mean_ms(now),
                analysis_ms_mean = self.analysis_duration.mean_ms(now),
                cycle_ms_mean = self.cycle_duration.mean_ms(now),
                cycle_ms_max = self.cycle_duration.max_ms(now),
                lookup_ms_mean = self.lookup_duration.mean_ms(now),
                timeouts_per_s = self.grab_timeouts.rate(now),
                frame_subscribers = stream.0,
                frames_in_flight = stream.1,
                frames_skipped = stream.2,
                phase = phase
            );
            self.last_info_summary = now;
        }
        if now.saturating_duration_since(self.last_debug_summary) >= Duration::from_secs(5) {
            crate::log_debug!(
                "capture_host",
                "summary",
                "capture host 5 second summary",
                sent_fps = self.display.sent_rate.rate(now),
                grab_fps = self.capture_rate.rate(now),
                grab_ms_mean = self.grab_duration.mean_ms(now),
                analysis_ms_mean = self.analysis_duration.mean_ms(now),
                cycle_ms_mean = self.cycle_duration.mean_ms(now),
                cycle_ms_max = self.cycle_duration.max_ms(now),
                lookup_ms_mean = self.lookup_duration.mean_ms(now),
                timeouts_per_s = self.grab_timeouts.rate(now),
                phase = phase
            );
            self.last_debug_summary = now;
        }
        *lock(capture_status_slot()) = Some(payload.clone());
        self.events.emit_value("capture://status", payload);
    }

    pub(super) fn publish_resource(&mut self, now: Instant, now_ms: u64) {
        let sample_result = catch_unwind(AssertUnwindSafe(|| self.resources.read()));
        let mut sampler_failed = sample_result.is_err();
        let sample = sample_result.ok();
        let gpu_local_bytes = if self.source_open {
            let gpu_result = catch_unwind(AssertUnwindSafe(|| self.source.gpu_local_bytes()));
            sampler_failed |= gpu_result.is_err();
            gpu_result.ok().flatten()
        } else {
            None
        };
        if sampler_failed && !self.resource_failure_active {
            crate::log_warn!("resources", "sampler_failed", "resource sampler panicked");
        } else if !sampler_failed && self.resource_failure_active {
            crate::log_info!(
                "resources",
                "sampler_recovered",
                "resource sampler recovered"
            );
        }
        self.resource_failure_active = sampler_failed;
        let mut payload = resource_payload(
            sample,
            gpu_local_bytes,
            self.capture_rate.rate(now),
            self.frame_age_ms(now_ms),
        );
        payload["draft_bar_cycle_ms_mean"] = json!(self.draft_duration.mean_ms(now));
        self.events.emit_value("resource://sample", payload);
    }
}

//! Analysis tick, candidate admission and top-bar reading of the capture host worker. Moved out of `capture_host.rs` unchanged; the worker type and its fields stay there.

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
    pub(super) fn clear_topbar(&mut self, reason: &'static str, drop_templates: bool) {
        if let Some(reader) = self.topbar_reader.as_mut() {
            reader.clear(drop_templates);
        }
        lock(&self.draft).clear_topbar(reason);
    }

    pub(super) fn observe_topbar(&mut self, observation: TopbarReadObservation) {
        let TopbarReadObservation {
            context,
            width,
            height,
            stride,
            frame_generation,
            observed_at_ms,
            session_epoch,
        } = observation;
        if self
            .topbar_reader
            .as_ref()
            .is_none_or(|reader| *reader.geometry() != context.geometry)
        {
            self.topbar_reader = Some(crate::topbar_cv::TopbarReader::new(context.geometry));
        }

        let occluded = std::array::from_fn(|index| {
            let slot = context.geometry.slots[index];
            let left = slot.portrait.x.min(slot.timer.x);
            let top = slot.portrait.y.min(slot.timer.y);
            let right = (slot.portrait.x + slot.portrait.width as i32)
                .max(slot.timer.x + slot.timer.width as i32);
            let bottom = (slot.portrait.y + slot.portrait.height as i32)
                .max(slot.timer.y + slot.timer.height as i32);
            let crop = Rect {
                x: left,
                y: top,
                width: u32::try_from(right - left).unwrap_or_default(),
                height: u32::try_from(bottom - top).unwrap_or_default(),
            };
            self.source
                .topbar_crop_occluded(crop)
                .is_none_or(|occluded| occluded)
        });
        let input = crate::topbar_cv::TopbarInput {
            session_epoch,
            frame_generation,
            observed_at_ms,
            game_clock_s: context.game_clock_s,
            occluded,
            force_recompute: false,
        };
        let frame = crate::topbar_cv::TopbarFrame {
            pixels: &self.topbar_buffer,
            width,
            height,
            stride,
        };
        let snapshot = catch_unwind(AssertUnwindSafe(|| {
            self.topbar_reader
                .as_mut()
                .expect("top-bar reader is initialized")
                .observe(&frame, &input)
        }));
        match snapshot {
            Ok(snapshot) => lock(&self.draft).observe_topbar(&snapshot),
            Err(_) => {
                self.topbar_reader = None;
                lock(&self.draft).clear_topbar("reader_failed");
            }
        }
    }

    pub(super) fn update_dead_enemy_marks(&self, now_ms: u64, gsi: Option<&GsiSnapshot>) {
        let command_generation = self.config.command_generation.load(Ordering::Acquire);
        let capture_active = self.capture_enabled
            && !self.recalibration_pending
            && !self.paused
            && !self.user_invalidated
            && self.occlusion != Some(true)
            && command_generation == self.command_generation;
        let (Some(output), Some(session_epoch)) = (self.output, self.session_epoch) else {
            return;
        };
        let Some(context) = topbar_read_context(
            Some(output),
            gsi,
            session_epoch,
            TOPBAR_READER_ENABLED.load(Ordering::Acquire),
            capture_active,
        ) else {
            return;
        };
        let dead_enemy_keys = {
            let draft = lock(&self.draft);
            draft.dead_enemy_hero_keys(Some(context.live_team), now_ms, session_epoch)
        };
        self.gsi
            .remove_dead_enemy_marks(&dead_enemy_keys, context.live_team, session_epoch);
    }

    pub(super) fn admit_candidate(&mut self, candidate: CandidateFrame, now_ms: u64) -> bool {
        let _invalidate_gate = lock(&FRAME_INVALIDATE_GATE);
        if !game_phase_allows_capture(self.game_phase)
            || self.recalibration_pending
            || self.user_invalidated
            || candidate.command_generation
                != self.config.command_generation.load(Ordering::Acquire)
        {
            self.latest_admitted.clear();
            return false;
        }
        if self.occlusion == Some(true) {
            return false;
        }
        let Some(controller) = self.controller.as_mut() else {
            return false;
        };
        let Some(calibration_generation) = controller.generation() else {
            return false;
        };
        let header = FrameHeader {
            source: CaptureSource::Dxgi,
            session_epoch: candidate.session_epoch,
            calibration_generation,
            output_id: candidate.output_id,
            sequence: candidate.sequence,
            acquired_at_ms: candidate.acquired_at_ms,
        };
        if controller.admit(&header, now_ms).is_err() {
            return false;
        }
        self.lost = false;
        self.latest_admitted
            .replace(AdmittedPixels { candidate, header });
        true
    }

    pub(super) fn analysis_tick(&mut self, now_ms: u64, gsi: Option<&GsiSnapshot>) {
        let commands = self.config.invalidation_state();
        let externally_invalidated =
            commands.invalidated || commands.generation != self.command_generation;
        let enemy = fresh_enemy_team(gsi);
        let crop_visible = self
            .controller
            .as_ref()
            .is_some_and(CaptureAccess::crop_visible)
            && game_phase_allows_capture(self.game_phase)
            && !self.recalibration_pending
            && !externally_invalidated
            && !self.user_invalidated;
        let latest_admitted = crop_visible.then(|| self.latest_admitted.read()).flatten();

        let mut coverage = if !game_phase_allows_capture(self.game_phase)
            || self.paused
            || externally_invalidated
            || self.user_invalidated
            || !self.capture_enabled
            || self.unsupported_reason.is_some()
            || self.recalibration_pending
            || self.lost
        {
            Coverage::Unavailable
        } else if self.occlusion == Some(true) {
            Coverage::Stale
        } else {
            self.controller
                .as_ref()
                .map_or(Coverage::Unavailable, |controller| {
                    controller.coverage(now_ms)
                })
        };

        // Hand the already-admitted minimap crop to Lab's bounded queue. This hook performs
        // no crop, encode, filesystem work, or blocking send on the capture thread.
        #[cfg(feature = "lab")]
        if coverage == Coverage::Valid
            && self.game_phase == Some(GamePhase::Live)
            && self.config.crop_confirmed()
            && self.recorder_snapshot.is_some()
            && gsi.as_ref().is_some_and(|snapshot| {
                snapshot.game_phase == Some(GamePhase::Live)
                    && snapshot.age_ms.is_some_and(|age| age <= 2_000)
            })
        {
            if let (
                Some(snapshot),
                Some(recorder_snapshot),
                Some(frame),
                Some(crop_rect),
                Some(output),
            ) = (
                gsi.as_ref(),
                self.recorder_snapshot.as_ref(),
                latest_admitted.as_ref(),
                self.profile_rect,
                self.output,
            ) {
                let candidate = &frame.candidate;
                if candidate.structural_ok
                    && snapshot.session_epoch == Some(candidate.session_epoch)
                    && recorder_snapshot.session_epoch == candidate.session_epoch
                {
                    let (ally_hero_ids, enemy_hero_ids) = self
                        .draft
                        .try_lock()
                        .ok()
                        .map(|draft| draft.recorder_lineups(recorder_snapshot.team_side))
                        .unwrap_or((None, None));
                    let team_side = recorder_snapshot.team_side.map(|side| match side {
                        crate::hero_stats::counters::Side::Radiant => "radiant".to_owned(),
                        crate::hero_stats::counters::Side::Dire => "dire".to_owned(),
                    });
                    let sample = crate::lab::minimap_recorder::FrameSample {
                        pixels: Arc::clone(&candidate.bgra),
                        width: candidate.width,
                        height: candidate.height,
                        stride: candidate.stride,
                        metadata: crate::lab::minimap_recorder::FrameMetadata {
                            session_epoch: candidate.session_epoch,
                            match_hash: recorder_snapshot.match_hash.clone(),
                            game_clock_seconds: recorder_snapshot.game_clock_seconds,
                            phase: "live".to_owned(),
                            capture_age_ms: now_ms.saturating_sub(candidate.acquired_at_ms),
                            captured_utc_ms: Some(
                                crate::lab::minimap_recorder::unix_time_ms().saturating_sub(
                                    now_ms.saturating_sub(candidate.acquired_at_ms),
                                ),
                            ),
                            crop_rect: crate::lab::minimap_recorder::RectData {
                                x: crop_rect.x,
                                y: crop_rect.y,
                                width: crop_rect.width,
                                height: crop_rect.height,
                            },
                            capture_size: crate::lab::minimap_recorder::Dimensions {
                                width: output.width,
                                height: output.height,
                            },
                            stale: false,
                            crop_confirmed: true,
                            game_build: None,
                            own_hero: if recorder_snapshot.own_hero_x.is_some()
                                || recorder_snapshot.own_hero_y.is_some()
                                || recorder_snapshot.own_hero_alive.is_some()
                                || recorder_snapshot.map_paused.is_some()
                            {
                                Some(crate::lab::minimap_recorder::OwnHeroFrameData {
                                    x: recorder_snapshot.own_hero_x,
                                    y: recorder_snapshot.own_hero_y,
                                    alive: recorder_snapshot.own_hero_alive,
                                    paused: recorder_snapshot.map_paused,
                                })
                            } else {
                                None
                            },
                            resolution: Some(crate::lab::minimap_recorder::Dimensions {
                                width: output.width,
                                height: output.height,
                            }),
                            dpi: Some(output.dpi),
                            capture_profile: self.profile_name.clone(),
                            dota_minimap_settings: Default::default(),
                            team_side,
                            ally_hero_ids,
                            enemy_hero_ids,
                        },
                    };
                    let _ = crate::lab::minimap_recorder::submit_from_capture_host(sample, now_ms);
                }
            }
        }

        let visible = latest_admitted.as_ref().and_then(|frame| {
            if coverage != Coverage::Valid
                || !frame.candidate.structural_ok
                || frame.candidate.command_generation != commands.generation
            {
                return None;
            }
            let pixels = &frame.candidate;
            let started = Instant::now();
            let mut report = self.analyzer.analyze(
                &pixels.bgra,
                pixels.width,
                pixels.height,
                pixels.stride,
                enemy,
            );
            // Inner crops have no HUD border. Their admitted structural state, rather
            // than analyze()'s Framed diagnostic, authorizes counts for this valid tick.
            if self.structural_mode() == StructuralMode::Inner {
                report.structural_ok = pixels.structural_ok;
            }
            let finished = Instant::now();
            self.analysis_duration
                .record(finished, finished.duration_since(started));
            // Only a frame this cycle delivered: an older one would count the wait, not the detection.
            if pixels.acquired_at_ms == now_ms {
                let since_start = finished.saturating_duration_since(self.started);
                crate::measure::perf::detect(since_start.as_secs_f64() * 1000.0 - now_ms as f64);
            }
            if self.config.command_generation.load(Ordering::Acquire) != pixels.command_generation {
                return None;
            }
            visible_count(Some(&report), enemy, coverage)
        });
        if self.config.command_generation.load(Ordering::Acquire) != commands.generation {
            coverage = Coverage::Unavailable;
        }
        let vision_reason = if visible.is_some() {
            None
        } else if coverage != Coverage::Valid {
            Some(match coverage {
                Coverage::Stale => "coverage_stale",
                _ => "coverage_unavailable",
            })
        } else {
            Some(match latest_admitted.as_ref() {
                None => "no_admitted_frame",
                Some(frame) if !frame.candidate.structural_ok => "structural_not_ok",
                Some(frame) if frame.candidate.command_generation != commands.generation => {
                    "command_generation_changed"
                }
                Some(_) if enemy.is_none() => "enemy_team_unknown",
                Some(_) => "count_unavailable",
            })
        };
        let gsi_events = self.new_gsi_events(gsi);
        let input = TickInput {
            now_ms,
            coverage,
            visible,
            own: own_gsi(gsi),
            gsi_events,
        };
        let output = self.risk.tick(&input);
        self.log_risk_sources(risk_source_state(&output, coverage, gsi, vision_reason));
        log_risk_events(&output, gsi);
        if let Some(notice) = group_missing_notice_for_test_cue(&output, coverage, gsi) {
            crate::risk_test_cue::offer(notice);
        }
        let admission = self.admission.tick(&admission_input(now_ms, coverage, gsi));
        self.log_admission(&admission);
        let mut payload = risk_payload(&output);
        payload["admitted_alert"] = json!(admission.alert_active);
        let changed = self.last_risk_payload.as_ref() != Some(&payload);
        let heartbeat_due = self
            .last_risk_emit_ms
            .and_then(|last_ms| now_ms.checked_sub(last_ms))
            .is_some_and(|elapsed_ms| elapsed_ms >= RISK_HEARTBEAT_MS);
        if changed || heartbeat_due {
            self.events.emit_value("risk://state", payload.clone());
            self.last_risk_payload = Some(payload);
            self.last_risk_emit_ms = Some(now_ms);
        }
    }

    /// Logs an admission, a correction and every change of the admitted alert state. The fields are
    /// the gate result only: no hero, player or account data.
    fn log_admission(&mut self, step: &crate::risk_admission::AdmissionStep) -> bool {
        if !step.admitted && !step.revised && step.alert_active == self.last_admission_active {
            return false;
        }
        let gate = match step.gate {
            kohbor_risk::admission::Gate::Admit => "admit",
            kohbor_risk::admission::Gate::Blocked(reason) => reason.as_str(),
        };
        crate::log_info!(
            "capture_host",
            "risk_admission",
            "risk admission changed",
            gate = gate,
            admitted = step.admitted,
            revised = step.revised,
            alert_active = step.alert_active,
            player_relative_gate = crate::risk_admission::M3_PLAYER_RELATIVE_GATE,
        );
        self.last_admission_active = step.alert_active;
        true
    }

    /// Logs the risk sources when they change (not every tick), so a live log shows
    /// which source kept the meter unknown. Returns true when a line was written.
    pub(super) fn log_risk_sources(&mut self, state: RiskSourceState) -> bool {
        if self.last_risk_sources.as_ref() == Some(&state) {
            return false;
        }
        crate::log_info!(
            "capture_host",
            "risk_sources",
            "risk sources changed",
            gsi_source = state.gsi_source,
            vision_source = state.vision_source,
            coverage = state.coverage,
            meter = state.meter,
            gsi_reason = state.gsi_reason,
            vision_reason = state.vision_reason,
            meter_reason = state.meter_reason,
        );
        self.last_risk_sources = Some(state);
        true
    }

    fn new_gsi_events(&mut self, gsi: Option<&GsiSnapshot>) -> Vec<&'static str> {
        let mut new_events = Vec::new();
        let Some(snapshot) = gsi else {
            return new_events;
        };
        // A different match (session epoch) starts a fresh key space.
        if snapshot.session_epoch != self.seen_gsi_epoch {
            self.seen_gsi_epoch = snapshot.session_epoch;
            self.seen_gsi_event_keys.clear();
            self.gsi_event_order.clear();
        }
        // Stale GSI is unknown: do not consume events the risk engine would ignore.
        if snapshot.age_ms.is_none_or(|age| age > 2000) {
            return new_events;
        }
        for event in &snapshot.recent_events {
            if !matches!(event.id, "health_low" | "health_danger") {
                continue;
            }
            let key = (event.id, event.at_ms);
            if self.seen_gsi_event_keys.insert(key) {
                self.gsi_event_order.push_back(key);
                new_events.push(event.id);
                while self.gsi_event_order.len() > MAX_SEEN_GSI_EVENT_KEYS {
                    if let Some(expired) = self.gsi_event_order.pop_front() {
                        self.seen_gsi_event_keys.remove(&expired);
                    }
                }
            }
        }
        new_events
    }
}

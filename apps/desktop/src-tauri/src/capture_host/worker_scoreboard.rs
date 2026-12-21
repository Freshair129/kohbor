//! Scoreboard reading, reference and level-template polling of the capture host worker. Moved out of `capture_host.rs` unchanged; the worker type and its fields stay there.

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
    /// Scoreboard panel sample gate. A sample (one grab of the scoreboard region) is due about
    /// 3 times per second only while ALL hold: supported output (1920x1080, 100 %), capture
    /// active, phase Live or Pregame with `in_match`, fresh GSI of this session epoch, the draft
    /// memory bound to the same epoch, and the occlusion of the grab region known. It runs on
    /// every opening, also after the roster is complete. No input hooks: the panel is detected
    /// from pixels only. References for hero identity are built once per epoch in the
    /// background; the other fields do not need them.
    ///
    /// Returns the per-row occlusion mask of a due sample. A window over the grab (e.g. the
    /// enemy timers strip of a Dire player over Radiant row 0, or the HUD band) masks only the
    /// rows whose read band it covers; those rows abstain and the panel check still runs on the
    /// others. When the occlusion is unknown or too few rows remain for the panel check, no grab
    /// is taken and a closed sample is fed instead (unknown is never "open").
    pub(super) fn scoreboard_sample_due(
        &mut self,
        now: Instant,
        output: OutputInfo,
        gsi: Option<&GsiSnapshot>,
        session_epoch: u64,
        capture_active: bool,
        command_generation: u64,
    ) -> Option<[bool; SLOT_COUNT]> {
        self.poll_scoreboard_references();
        self.poll_level_templates();
        if self.scoreboard.bind(session_epoch) {
            self.publish_scoreboard();
        }
        let (memory_epoch, has_matcher) = {
            let memory = lock(&self.draft);
            (memory.session_epoch(), memory.has_matcher())
        };
        self.scoreboard_diag.evaluated = true;
        if let Some(reason) = scoreboard_gate_failure(
            Some(output),
            gsi,
            session_epoch,
            capture_active && command_generation == self.command_generation,
            memory_epoch,
        ) {
            self.scoreboard_diag.skip(reason);
            if self.scoreboard.suspend() {
                self.publish_scoreboard();
            }
            return None;
        }
        self.request_level_templates();
        if !has_matcher {
            self.request_scoreboard_references(session_epoch);
        }
        if !self.scoreboard.take_sample_slot(now) {
            return None;
        }
        self.scoreboard_diag.samples_attempted += 1;
        let mask = match self
            .source
            .scoreboard_crop_occluded(crate::scoreboard_reader::GRAB_RECT)
        {
            Some(false) => Some([false; SLOT_COUNT]),
            None => {
                self.scoreboard_diag.skip("occlusion_unknown");
                None
            }
            Some(true) => {
                let mask: [bool; SLOT_COUNT] = std::array::from_fn(|slot| {
                    self.source
                        .scoreboard_crop_occluded(crate::scoreboard_reader::row_read_rect(slot))
                        != Some(false)
                });
                let clear = mask.iter().filter(|occluded| !**occluded).count();
                self.scoreboard_diag.last_sample_rows_clear = Some(clear);
                if !crate::scoreboard_reader::panel_detectable(&mask) {
                    self.scoreboard_diag.skip("rows_occluded");
                }
                crate::scoreboard_reader::panel_detectable(&mask).then_some(mask)
            }
        };
        if mask == Some([false; SLOT_COUNT]) {
            self.scoreboard_diag.last_sample_rows_clear = Some(SLOT_COUNT);
        }
        if mask.is_some() {
            self.scoreboard_diag.samples_due += 1;
        }
        if mask.is_none() {
            let (event, _) = self.scoreboard.sample(false, now);
            if event != crate::scoreboard_reader::EdgeEvent::None {
                self.publish_scoreboard();
            }
        }
        mask
    }

    /// The published panel state never outlives its conditions: it is cleared at once when the
    /// GSI context of the scoreboard gate no longer holds (phase not Live/Pregame, not in a
    /// match, stale GSI, another session epoch) and when no panel sample arrived for
    /// `STALE_SAMPLE_AFTER` (e.g. capture paused, minimap occluded, grabs failing).
    pub(super) fn scoreboard_watchdog(&mut self, now: Instant, gsi: Option<&GsiSnapshot>) {
        let bound_epoch = self.scoreboard.snapshot().map(|snapshot| snapshot.epoch);
        let context_holds = gsi.is_some_and(|snapshot| {
            matches!(
                snapshot.game_phase,
                Some(GamePhase::Live | GamePhase::Pregame)
            ) && snapshot.in_match
                && snapshot
                    .age_ms
                    .is_some_and(|age| age <= kohbor_gsi::FRESH_MAX_AGE_MS)
                && snapshot.session_epoch.is_some()
                && snapshot.session_epoch == bound_epoch
        });
        if (!context_holds || self.scoreboard.open_but_stale(now)) && self.scoreboard.suspend() {
            self.publish_scoreboard();
        }
        self.log_scoreboard_diag(now, gsi);
    }

    /// Count-only diagnostics of the scoreboard sampler, one line every `SCOREBOARD_DIAG_INTERVAL`
    /// while the GSI phase is Live, emitted from the cycle itself so it also appears when every
    /// sample is skipped (or the sampler is never reached). Counts cover the last interval.
    pub(super) fn log_scoreboard_diag(&mut self, now: Instant, gsi: Option<&GsiSnapshot>) {
        let live = gsi.is_some_and(|snapshot| snapshot.game_phase == Some(GamePhase::Live));
        let diag = &mut self.scoreboard_diag;
        if live && !diag.evaluated {
            diag.skip("not_reached");
        }
        diag.evaluated = false;
        if !live {
            *diag = ScoreboardDiag::default();
            return;
        }
        let started = *diag.window_started.get_or_insert(now);
        if now.saturating_duration_since(started) < SCOREBOARD_DIAG_INTERVAL {
            return;
        }
        let snapshot = self.scoreboard.snapshot();
        let (panel_open, reads, openings) = snapshot.map_or((false, 0, 0), |s| {
            (s.panel_open, s.reads_total, s.openings_total)
        });
        let d = std::mem::take(&mut self.scoreboard_diag);
        let skipped = |name: &str| {
            d.skipped
                .iter()
                .find(|(reason, _)| *reason == name)
                .map_or(0, |(_, count)| *count)
        };
        crate::log_info!(
            "capture_host",
            "scoreboard_diag",
            "scoreboard sampler counts",
            samples_attempted = d.samples_attempted,
            samples_due = d.samples_due,
            samples_taken = d.samples_taken,
            panel_open = panel_open,
            reads_total = reads,
            openings_total = openings,
            last_sample_rows_clear = d.last_sample_rows_clear.map_or(-1, |n| n as i64),
            panel_flat_rejects = d.panel_flat_rejects,
            reads_skipped_frame_closed = d.reads_skipped_frame_closed
        );
        // Split from `scoreboard_diag` (19 fields there exceeded the logger's 16-field cap and
        // dropped the last three keys in sort order). Same window, same counts.
        crate::log_info!(
            "capture_host",
            "scoreboard_diag_skips",
            "scoreboard sampler skip counts",
            skipped_by_gate_not_reached = skipped("not_reached"),
            skipped_by_gate_no_gsi = skipped("no_gsi"),
            skipped_by_gate_output = skipped("output"),
            skipped_by_gate_capture_inactive = skipped("capture_inactive"),
            skipped_by_gate_phase = skipped("phase"),
            skipped_by_gate_in_match = skipped("in_match"),
            skipped_by_gate_gsi_stale = skipped("gsi_stale"),
            skipped_by_gate_epoch = skipped("epoch"),
            skipped_by_gate_memory_epoch = skipped("memory_epoch"),
            skipped_by_gate_occlusion_unknown = skipped("occlusion_unknown"),
            skipped_by_gate_rows_occluded = skipped("rows_occluded"),
            skipped_by_gate_frame_unusable = d.samples_due.saturating_sub(d.samples_taken)
        );
        self.scoreboard_diag.window_started = Some(now);
    }

    /// Build references off the capture thread, once per session epoch (the VPK read must not
    /// stall the Live minimap loop). Draft references, when the draft was seen, are reused.
    fn request_scoreboard_references(&mut self, epoch: u64) {
        if self.scoreboard_refs_epoch == Some(epoch) || self.scoreboard_refs_pending.is_some() {
            return;
        }
        self.scoreboard_refs_epoch = Some(epoch);
        let (sender, receiver) = std::sync::mpsc::channel();
        let build = self.draft_references;
        let spawned = thread::Builder::new()
            .name("kohbor-scoreboard-refs".to_owned())
            .spawn(move || {
                let _ = sender.send(build());
            });
        if spawned.is_ok() {
            self.scoreboard_refs_pending = Some((epoch, receiver));
        }
    }

    /// Render the level templates off the capture thread, once per worker.
    fn request_level_templates(&mut self) {
        if self.scoreboard_levels_requested {
            return;
        }
        self.scoreboard_levels_requested = true;
        let (sender, receiver) = std::sync::mpsc::channel();
        let build = self.level_templates;
        let spawned = thread::Builder::new()
            .name("kohbor-scoreboard-levels".to_owned())
            .spawn(move || {
                let _ = sender.send(build());
            });
        if spawned.is_ok() {
            self.scoreboard_levels_pending = Some(receiver);
        }
    }

    fn poll_level_templates(&mut self) {
        let Some(receiver) = self.scoreboard_levels_pending.as_ref() else {
            return;
        };
        match receiver.try_recv() {
            Ok(templates) => {
                self.scoreboard_levels_pending = None;
                self.scoreboard_levels = templates;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.scoreboard_levels_pending = None;
            }
        }
    }

    pub(super) fn poll_scoreboard_references(&mut self) {
        let Some((epoch, receiver)) = self.scoreboard_refs_pending.as_ref() else {
            return;
        };
        let epoch = *epoch;
        match receiver.try_recv() {
            Ok(matcher) => {
                self.scoreboard_refs_pending = None;
                // Installed only if the memory still holds that session and has no references.
                let _ = lock(&self.draft).install_scoreboard_references(epoch, matcher);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.scoreboard_refs_pending = None;
            }
        }
    }

    /// One panel sample: debounce the open/closed state from the grabbed crop and, when a read
    /// is due (opening edge, refresh, re-read while open), read the rows, merge heroes into the
    /// roster under the hold rule and update the held snapshot. Pixels are zeroed afterwards;
    /// only counts are logged.
    pub(super) fn observe_scoreboard(
        &mut self,
        grab: ScoreboardGrab,
        session_epoch: u64,
        now: Instant,
        game_clock_s: Option<i64>,
    ) {
        let fresh_epoch = self.gsi.read().session_epoch == Some(session_epoch);
        let frame = crate::scoreboard_reader::ScoreboardFrame {
            pixels: &self.scoreboard_buffer,
            width: grab.width,
            height: grab.height,
            stride: grab.stride,
            occluded_rows: grab.occluded_rows,
        };
        self.scoreboard_diag.samples_taken += 1;
        let check = crate::scoreboard_reader::panel_check(&frame);
        if fresh_epoch && check.rejected_by_flat_clause() {
            self.scoreboard_diag.panel_flat_rejects += 1;
        }
        let open = fresh_epoch && check.open();
        let (event, read) = self.scoreboard.sample_read(open, now);
        // A due read is taken only on a frame whose own panel check passed; on a failing frame
        // (the panel closing before the 2-sample debounce ends) it is skipped and stays due.
        let read_due = read == crate::scoreboard_reader::SampleRead::Read;
        if read == crate::scoreboard_reader::SampleRead::SkippedFrameClosed {
            self.scoreboard_diag.reads_skipped_frame_closed += 1;
        }
        // LAB-002 (Lab builds, KOHBOR_LAB_DEBUG_CLIPS=1 only): copy this crop into the debug
        // clip ring before the buffer is zeroed. A no-op when the service is off.
        #[cfg(feature = "lab")]
        crate::lab::debug_clips::on_scoreboard_sample(
            &frame,
            check,
            event,
            read_due,
            fresh_epoch,
            session_epoch,
            game_clock_s,
            now,
        );
        self.scoreboard_suspect.bind(session_epoch);
        if event == crate::scoreboard_reader::EdgeEvent::Opened {
            self.scoreboard_suspect.opened(now);
        }
        let mut log = None;
        let mut suspect = None;
        let mut roster_log = None;
        let mut scores_log = None;
        let mut conflicts_log = Vec::new();
        if read_due {
            let rows = crate::scoreboard_reader::read_rows(&frame, self.scoreboard_levels.as_ref());
            let (merge, confirmed, accepted, roster_state, slot_scores, conflicts) = {
                let mut memory = lock(&self.draft);
                let scored = memory.scoreboard_matcher().map(|matcher| {
                    crate::scoreboard_reader::read_portraits_scored(matcher, &frame)
                });
                let readings = scored.as_ref().map(|rows| {
                    rows.iter()
                        .map(|(hero, _)| hero.clone())
                        .collect::<Vec<_>>()
                });
                let accepted = readings
                    .as_ref()
                    .map(|readings| readings.iter().flatten().count());
                let merge = readings
                    .as_ref()
                    .and_then(|readings| memory.observe_scoreboard(session_epoch, readings));
                let roster_state = readings
                    .as_ref()
                    .filter(|_| merge.is_some())
                    .map(|readings| RosterState::new(&memory.roster().slots, readings));
                // A hero counts as observed only when the roster now holds what this read saw
                // (accepted or agreed); conflicts and duplicates change nothing. A hero held in
                // two or more slots is unknown, so it is never confirmed (owner 2026-12-11).
                let confirmed: Vec<Option<String>> = (0..crate::draft_bar::SLOT_COUNT)
                    .map(|slot| {
                        let reading = readings.as_ref()?.get(slot)?.as_ref()?;
                        let held = crate::draft_roster::output_hero(&memory.roster().slots, slot)?;
                        (merge.is_some() && held == reading.hero_id)
                            .then(|| reading.hero_id.clone())
                    })
                    .collect();
                let slot_scores = scored.map(|rows| {
                    slot_scores_after_merge(
                        rows.iter().map(|(_, score)| *score).collect(),
                        merge.is_some(),
                        &confirmed,
                    )
                });
                // Log-only: rows the matcher accepted that the hold rule refused because the
                // slot holds a different hero. Nothing here changes the roster.
                let conflicts = match (&slot_scores, &readings) {
                    (Some(scores), Some(readings)) if merge.is_some() => {
                        let held: Vec<Option<&str>> = memory
                            .roster()
                            .slots
                            .iter()
                            .map(|profile| profile.hero.value.as_deref())
                            .collect();
                        roster_conflicts(scores, readings, &held)
                    }
                    _ => Vec::new(),
                };
                (
                    merge,
                    confirmed,
                    accepted,
                    roster_state,
                    slot_scores,
                    conflicts,
                )
            };
            for conflict in conflicts {
                if self
                    .scoreboard_conflict_log
                    .admit(session_epoch, conflict.row, now)
                {
                    conflicts_log.push((conflict, self.scoreboard_conflict_log.emitted));
                }
            }
            // Indicator fields and levels are stored only from a confirmed read (owner
            // 2026-12-11); an unconfirmed one still logs what it read.
            let read_confirmed = crate::scoreboard_reader::read_confirmed(accepted);
            let fields =
                self.scoreboard
                    .apply_read(now, game_clock_s, &confirmed, &rows, read_confirmed);
            if let Some(accepted) = accepted {
                self.scoreboard.note_identity_read(accepted);
            }
            let snapshot = self.scoreboard.snapshot();
            // The panel check passed but the read found no scoreboard portrait: a suspected
            // false opening. Numbers of the panel check only (no pixels), once per opening.
            if accepted == Some(0) {
                if let Some((snapshot, stats)) =
                    snapshot.zip(crate::scoreboard_reader::panel_row_stats(&frame))
                {
                    if self.scoreboard_suspect.admit(snapshot.openings_total, now) {
                        let opened_at = snapshot.opened_at.unwrap_or(now);
                        suspect = Some(FalseOpenSuspect::new(
                            &stats,
                            snapshot.openings_total,
                            0,
                            snapshot.opening_reads,
                            now.saturating_duration_since(opened_at),
                            self.scoreboard_suspect
                                .previous_opening_at
                                .map(|at| opened_at.saturating_duration_since(at)),
                        ));
                    }
                }
            }
            let confirmed = snapshot.is_some_and(|snapshot| snapshot.panel_confirmed(now));
            if let Some(state) = roster_state {
                if self
                    .scoreboard_roster_log
                    .admit(session_epoch, confirmed, now)
                {
                    roster_log = Some(state);
                }
            }
            if let Some(scores) = slot_scores {
                // Confirmed or not: failing reads (all rows abstain) are the ones to diagnose.
                // Separate budgets per kind, so false openings never starve a confirmed line.
                if self
                    .scoreboard_scores_log
                    .admit(session_epoch, scores.len(), confirmed, now)
                {
                    let opening = self.scoreboard.snapshot().map_or(0, |s| s.openings_total);
                    // Log-only luminance of the portrait boxes, computed only for an admitted
                    // line and before the buffer is zeroed below; numbers only, no pixels kept.
                    let luma = crate::scoreboard_reader::portrait_luma(&frame);
                    // Log-only: the panel-check strip numbers of this read, so confirmed (real)
                    // and unconfirmed (false) openings can be compared. Same rule, unchanged.
                    let panel = crate::scoreboard_reader::panel_row_stats(&frame)
                        .map(|stats| PanelStripCsv::new(&stats))
                        .unwrap_or_default();
                    scores_log = Some((scores, luma, panel, opening, confirmed));
                }
            }
            log = Some(ScoreboardLog {
                merge,
                fields,
                confirmed,
            });
        }
        self.scoreboard_buffer.fill(0);
        self.scoreboard_buffer.clear();
        if event != crate::scoreboard_reader::EdgeEvent::None || log.is_some() {
            self.publish_scoreboard();
        }
        if let Some(log) = log {
            self.log_scoreboard(log);
        }
        if let Some(suspect) = suspect {
            #[cfg(feature = "lab")]
            let opening = suspect.opening;
            self.log_false_open_suspect(suspect, game_clock_s);
            #[cfg(feature = "lab")]
            crate::lab::debug_clips::trigger(
                crate::lab::debug_clips::Trigger::false_open_suspect(
                    self.scoreboard_suspect.emitted,
                    opening,
                    game_clock_s,
                ),
                session_epoch,
                now,
            );
        }
        if let Some(state) = roster_log {
            #[cfg(feature = "lab")]
            let abstained = state.abstained_mask != 0;
            self.log_roster_state(state, game_clock_s);
            #[cfg(feature = "lab")]
            if abstained {
                crate::lab::debug_clips::trigger(
                    crate::lab::debug_clips::Trigger::abstained_rows(
                        self.scoreboard_roster_log.emitted,
                        self.scoreboard.snapshot().map_or(0, |s| s.openings_total),
                        game_clock_s,
                    ),
                    session_epoch,
                    now,
                );
            }
        }
        if let Some((scores, luma, panel, opening, confirmed)) = scores_log {
            self.log_slot_scores(&scores, &luma, &panel, opening, confirmed, game_clock_s);
            #[cfg(feature = "lab")]
            if !confirmed {
                crate::lab::debug_clips::trigger(
                    crate::lab::debug_clips::Trigger::unconfirmed_read(
                        self.scoreboard_scores_log.emitted(false),
                        opening,
                        game_clock_s,
                    ),
                    session_epoch,
                    now,
                );
            }
        }
        for (conflict, emitted) in conflicts_log {
            Self::log_roster_conflict(&conflict, emitted, game_clock_s);
        }
    }

    fn publish_scoreboard(&self) {
        *lock(&SCOREBOARD_SNAPSHOT) = self.scoreboard.snapshot().cloned();
    }

    /// Counts only, on change and at most every 10 s otherwise. No hero ids, names or pixels.
    fn log_scoreboard(&mut self, read: ScoreboardLog) {
        const SCOREBOARD_LOG_INTERVAL: Duration = Duration::from_secs(10);
        let now = Instant::now();
        if self.scoreboard_log.as_ref().is_some_and(|(last, at)| {
            *last == read && now.saturating_duration_since(*at) < SCOREBOARD_LOG_INTERVAL
        }) {
            return;
        }
        let heroes = lock(&self.draft).roster().counts().heroes;
        let merge = read.merge.unwrap_or_default();
        let (reads, openings) = self
            .scoreboard
            .snapshot()
            .map_or((0, 0), |s| (s.reads_total, s.openings_total));
        crate::log_info!(
            "capture_host",
            "scoreboard_read",
            "scoreboard read",
            accepted = merge.accepted,
            agreed = merge.agreed,
            abstained = merge.abstained,
            conflicts = merge.conflicts,
            duplicates = merge.duplicates,
            heroes = heroes,
            hero_rows = read.fields.heroes,
            scepter_rows = read.fields.scepter,
            shard_rows = read.fields.shard,
            talent_rows = read.fields.talents,
            ult_rows = read.fields.ult,
            level_rows = read.fields.level,
            reads = reads,
            openings = openings,
            slots = 10,
            confirmed = read.confirmed
        );
        self.scoreboard_log = Some((read, now));
    }
}

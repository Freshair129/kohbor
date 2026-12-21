//! Draft-bar capture and its rate-limited logs in the capture host worker. Moved out of `capture_host.rs` unchanged; the worker type and its fields stay there.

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
    /// Per-slot best match score (hundredths) and reason, on change and at most every 5 s, so a
    /// live test shows how close 5b matching gets. No hero names.
    fn log_draft_scores(&mut self, frame: bool) {
        const SCORE_LOG_INTERVAL: Duration = Duration::from_secs(5);
        if !frame {
            return;
        }
        let Some(slots) = lock(&self.draft).slot_scores() else {
            return;
        };
        let scores: Vec<u8> = slots.iter().map(|(score, _, _)| *score).collect();
        let now = Instant::now();
        if self.draft_log_scores.as_ref().is_some_and(|(last, at)| {
            *last == scores || now.saturating_duration_since(*at) < SCORE_LOG_INTERVAL
        }) {
            return;
        }
        // The logger keeps scalar fields only, so the ten values are space-separated strings.
        let join = |values: Vec<String>| values.join(" ");
        crate::log_info!(
            "capture_host",
            "draft_bar_scores",
            "draft bar 5b best score per slot",
            scores = join(scores.iter().map(u8::to_string).collect()),
            margins = join(
                slots
                    .iter()
                    .map(|(_, margin, _)| margin.to_string())
                    .collect()
            ),
            reasons = join(
                slots
                    .iter()
                    .map(|(_, _, reason)| (*reason).to_owned())
                    .collect()
            ),
            threshold = 82,
            margin_threshold = 8
        );
        self.draft_log_scores = Some((scores, now));
    }

    /// Info logs for the live draft, on change only: capture started or skipped with the
    /// first blocking reason, and the Draft Bar 5b identified-slot count. Reasons are codes or
    /// geometry text; hero names, pixels and identifiers never reach the log.
    pub(super) fn log_draft_capture(&mut self, gsi: Option<&GsiSnapshot>) {
        let in_draft = gsi.is_some_and(|snapshot| snapshot.game_phase == Some(GamePhase::Draft));
        if !in_draft {
            if self.draft_log_state.take().is_some() {
                crate::log_info!(
                    "capture_host",
                    "draft_capture_ended",
                    "draft bar capture ended with the draft phase"
                );
            }
            self.draft_log_identified = None;
            self.draft_log_scores = None;
            self.draft_log_roster = None;
            self.draft_log_identify = None;
            return;
        }
        if let Some(snapshot) = gsi.filter(|snapshot| draft_gate(snapshot).is_ok()) {
            if self.draft_log_identify != Some(snapshot.draft_screen) {
                crate::log_info!(
                    "capture_host",
                    "draft_identify_gate",
                    "draft bar identification gate changed (frames are scored only on the hero-selection and strategy-time screens)",
                    identify = snapshot.draft_screen.is_some(),
                    draft_screen = snapshot.draft_screen.unwrap_or("none")
                );
                self.draft_log_identify = Some(snapshot.draft_screen);
            }
        }
        let (frame, detail, identified) = {
            let memory = lock(&self.draft);
            let (frame, detail, identified) = memory.log_summary();
            (frame, detail.map(str::to_owned), identified)
        };
        let state = match gsi.map(draft_gate) {
            Some(Err(reason)) => ("skipped", reason.to_owned()),
            None => ("skipped", "no_gsi".to_owned()),
            Some(Ok(_)) => match detail {
                Some(reason) => ("skipped", reason),
                None if frame => ("started", String::new()),
                None => ("skipped", "awaiting_frame".to_owned()),
            },
        };
        if self.draft_log_state.as_ref() != Some(&state) {
            if state.0 == "started" {
                crate::log_info!(
                    "capture_host",
                    "draft_capture_started",
                    "draft bar capture started"
                );
            } else {
                crate::log_info!(
                    "capture_host",
                    "draft_capture_skipped",
                    "draft bar capture skipped",
                    reason = state.1.clone()
                );
            }
            self.draft_log_state = Some(state);
        }
        if frame && self.draft_log_identified != Some(identified) {
            crate::log_info!(
                "capture_host",
                "draft_bar_identified",
                "draft bar 5b identified slots changed",
                identified = identified,
                slots = 10
            );
            self.draft_log_identified = Some(identified);
        }
        self.log_draft_scores(frame);
        let counts = lock(&self.draft).roster().counts();
        if frame && self.draft_log_roster != Some(counts) {
            crate::log_info!(
                "capture_host",
                "draft_roster_changed",
                "draft slot roster changed",
                heroes = counts.heroes,
                colours = counts.colours,
                lanes = counts.lanes,
                own_slot_known = counts.own_slot_known
            );
            self.draft_log_roster = Some(counts);
        }
    }

    pub(super) fn capture_draft(&mut self, now: Instant, epoch: u64) {
        let draft = self.draft.clone();
        if !self.source_open && now < self.next_open_at {
            return;
        }
        self.ensure_source(now);
        if !self.source_open {
            let reason = self
                .phase_detail
                .as_deref()
                .or(self.unsupported_reason)
                .unwrap_or("capture_reopening");
            lock(&draft).withdraw(Some(reason.to_owned()));
            return;
        }
        let Some(output) = self.source.output() else {
            lock(&draft).withdraw(Some("output_unavailable".to_owned()));
            self.close_source("output_unavailable");
            self.schedule_retry(now);
            return;
        };
        let geometry = if output.dpi == 96 {
            draft_bar_geometry(output.width, output.height, 100).map_err(|err| err.reason)
        } else {
            Err(format!(
                "Draft bar requires 96 DPI (100%). Observed {} DPI at {}x{}",
                output.dpi, output.width, output.height
            ))
        };
        let geometry = match geometry {
            Ok(geometry) => geometry,
            Err(reason) => {
                lock(&draft).withdraw(Some(reason));
                self.close_source("draft_output_unsupported");
                self.schedule_retry(now);
                return;
            }
        };
        let Some(window) = self.source.game_window() else {
            lock(&draft).withdraw(Some("no_game_window".to_owned()));
            return;
        };
        if self.source.output_screen_rect() != Some(window) {
            lock(&draft).withdraw(Some("draft_window_not_aligned".to_owned()));
            self.close_source("draft_window_not_aligned");
            self.schedule_retry(now);
            return;
        }
        let rect = geometry.strip_rect;
        if self.source.crop_occluded(rect) != Some(false) {
            lock(&draft).withdraw(Some("draft_window_visibility_unconfirmed".to_owned()));
            return;
        }
        if lock(&draft).needs_references() {
            let matcher = (self.draft_references)();
            lock(&draft).install_references(matcher);
            // Recheck geometry and GSI on the next cycle after reading the archive.
            return;
        }
        let command_generation = self.command_generation;
        let mut scratch = DraftPixels::default();
        let started = Instant::now();
        let result = self.source.grab(rect, CAPTURE_TIMEOUT_MS, &mut scratch.0);
        let finished = Instant::now();
        self.grab_duration
            .record(finished, finished.saturating_duration_since(started));
        match result {
            Grab::Frame {
                width,
                height,
                stride,
                ..
            } if width == rect.width
                && height == rect.height
                && stride == width * 4
                && scratch.0.len() == (stride * height) as usize =>
            {
                let fresh = self.gsi.read();
                if draft_epoch(&fresh) == Some(epoch)
                    && self.config.command_generation.load(Ordering::Acquire) == command_generation
                    && !self.config.get().paused
                    && !HOST_STOP.load(Ordering::Acquire)
                    && self.source.game_window() == Some(window)
                    && self.source.crop_occluded(rect) == Some(false)
                {
                    // Owner 2026-12-11: score and merge only hero-selection and strategy-time
                    // frames. TEAM_SHOWCASE frames are kept for display only.
                    if let Some(screen) = fresh.draft_screen {
                        let changes = lock(&draft).accept(&scratch.0, &geometry, finished);
                        for change in changes {
                            self.log_draft_slot_change(&change, epoch, screen, fresh.game_clock_s);
                        }
                    } else {
                        lock(&draft).accept_display_only(&scratch.0, finished);
                    }
                    self.record_grab(now);
                    self.retry.reset();
                } else {
                    lock(&draft).withdraw(None);
                }
            }
            Grab::Timeout => {
                self.grab_timeouts.record(now);
            }
            Grab::AccessLost | Grab::Failed(_) | Grab::Frame { .. } => {
                lock(&draft).withdraw(Some("draft_grab_unavailable".to_owned()));
                self.close_source("draft_grab_unavailable");
                self.schedule_retry(now);
            }
        }
    }

    /// One `draft_slot_hero_changed` line (owner 2026-12-11): a draft-strip reading set or
    /// replaced a slot's roster hero. Hero ids are game facts; no pixels or player data. At most
    /// `SLOT_CHANGE_LOG_MAX` lines per session epoch; the line number is `emitted`.
    fn log_draft_slot_change(
        &mut self,
        change: &crate::draft_roster::HeroChange,
        epoch: u64,
        draft_screen: &'static str,
        game_clock_s: Option<i64>,
    ) {
        if !self.draft_slot_change_log.admit(epoch) {
            return;
        }
        let hundredths = |value: f32| (value.clamp(0.0, 1.0) * 100.0).round() as i32;
        crate::log_info!(
            "capture_host",
            "draft_slot_hero_changed",
            "draft strip set or replaced a slot hero in the roster",
            slot = change.slot,
            old_hero_id = change.old_hero_id.as_deref().unwrap_or("none"),
            new_hero_id = change.new_hero_id.as_str(),
            score_x100 = hundredths(change.confidence),
            margin_x100 = hundredths(change.margin),
            draft_screen = draft_screen,
            game_clock_s = game_clock_s.unwrap_or(-1),
            emitted = self.draft_slot_change_log.emitted
        );
    }

    /// One `draft_roster_duplicate_heroes` line whenever the set of slots holding a hero that
    /// another slot also holds changes (session included). Those slots are unknown for every
    /// output; the roster memory is unchanged. Hero ids are game facts; no pixels.
    pub(super) fn log_roster_duplicates(&mut self, gsi: Option<&GsiSnapshot>) {
        let (epoch, mask, heroes) = {
            let memory = lock(&self.draft);
            let slots = &memory.roster().slots;
            (
                memory.session_epoch(),
                crate::draft_roster::duplicate_hero_mask(slots),
                crate::draft_roster::duplicated_heroes(slots).join(","),
            )
        };
        let previous = self.roster_duplicate_log;
        if previous.is_none_or(|(_, last)| last == 0) && mask == 0 {
            self.roster_duplicate_log = Some((epoch, 0));
            return;
        }
        if previous == Some((epoch, mask)) {
            return;
        }
        self.roster_duplicate_log = Some((epoch, mask));
        crate::log_info!(
            "capture_host",
            "draft_roster_duplicate_heroes",
            "roster slots holding a hero held in another slot changed; those slots are unknown for output",
            slots_mask = mask,
            slots = mask.count_ones(),
            hero_ids = heroes,
            game_clock_s = gsi.and_then(|snapshot| snapshot.game_clock_s).unwrap_or(-1)
        );
    }

    /// One `scoreboard_roster_conflict` line: a row the matcher accepted (score and margin
    /// passed) that the roster refused because the slot holds a different hero. Hero ids are game
    /// facts; no pixels. Rate-limited per row by `RosterConflictLog`.
    pub(super) fn log_roster_conflict(
        conflict: &RosterConflict,
        emitted: u32,
        game_clock_s: Option<i64>,
    ) {
        let hundredths = |value: f32| (value.clamp(0.0, 1.0) * 100.0).round() as i32;
        crate::log_info!(
            "capture_host",
            "scoreboard_roster_conflict",
            "scoreboard row accepted by the matcher but refused by the roster hold rule",
            row = conflict.row,
            held_hero_id = conflict.held_hero_id.as_str(),
            read_hero_id = conflict.read_hero_id.as_str(),
            best_x100 = hundredths(conflict.best),
            margin_x100 = hundredths(conflict.margin),
            game_clock_s = game_clock_s.unwrap_or(-1),
            emitted = emitted
        );
    }

    /// One `scoreboard_slot_scores` line after a scored read, confirmed or not (`confirmed`
    /// 0/1): per row the best score, the runner-up, the margin (hundredths, -1 = no score) and a
    /// coded reason (see `SlotScoreReason`), plus the panel-check strip mean and SD x10 per row.
    /// Numbers only: no hero ids, names or pixels. 15 of the logger's 16 fields.
    pub(super) fn log_slot_scores(
        &self,
        scores: &[crate::scoreboard_reader::SlotScore],
        luma: &crate::scoreboard_reader::PortraitLuma,
        panel: &PanelStripCsv,
        opening: u64,
        confirmed: bool,
        game_clock_s: Option<i64>,
    ) {
        let line = crate::scoreboard_reader::encode_slot_scores(scores);
        crate::log_info!(
            "capture_host",
            "scoreboard_slot_scores",
            "scoreboard row scores after a scoreboard read",
            best_x100 = line.best_x100,
            second_x100 = line.second_x100,
            margin_x100 = line.margin_x100,
            reasons = line.reasons,
            flat_mask = line.flat_mask,
            // Portrait-box mean luminance 0..255 per row (-1 = occluded), row 0 top/bottom
            // half means and top-half SD: tooltip over row 0 (dark, flat top) vs a portrait.
            portrait_luma = luma.rows.as_str(),
            row0_top_luma = luma.row0_top,
            row0_bottom_luma = luma.row0_bottom,
            row0_top_sd = luma.row0_top_sd,
            // Panel-check gap strip per row (-1 = masked): mean 0..255 and SD x10.
            panel_mean = panel.mean.as_str(),
            panel_sd_x10 = panel.sd_x10.as_str(),
            opening = opening,
            confirmed = u8::from(confirmed),
            game_clock_s = game_clock_s.unwrap_or(-1),
            // Count within this line's kind (confirmed and unconfirmed have separate budgets).
            emitted = self.scoreboard_scores_log.emitted(confirmed)
        );
    }

    /// One `scoreboard_roster_state` line: which roster slots still lack a hero after a confirmed
    /// read and which abstained in it. Counts and slot bitmasks only (bit n = slot n).
    pub(super) fn log_roster_state(&self, state: RosterState, game_clock_s: Option<i64>) {
        let own_side = self
            .gsi
            .read()
            .team
            .as_deref()
            .and_then(crate::hero_stats::counters::Side::from_slot_team)
            .map(|side| match side {
                crate::hero_stats::counters::Side::Radiant => "radiant",
                crate::hero_stats::counters::Side::Dire => "dire",
            });
        crate::log_info!(
            "capture_host",
            "scoreboard_roster_state",
            "roster slots after a confirmed scoreboard read",
            radiant_known = state.radiant_known,
            dire_known = state.dire_known,
            unknown_slots_mask = state.unknown_mask,
            abstained_slots_mask = state.abstained_mask,
            own_side = own_side,
            enemy_known = own_side.and_then(|side| state.enemy_known(side)),
            game_clock_s = game_clock_s.unwrap_or(-1),
            emitted = self.scoreboard_roster_log.emitted
        );
    }

    /// One `scoreboard_false_open_suspect` line: numbers of the panel check that passed on a
    /// frame whose read accepted no portrait. Counts and luminance statistics only.
    pub(super) fn log_false_open_suspect(
        &self,
        suspect: FalseOpenSuspect,
        game_clock_s: Option<i64>,
    ) {
        crate::log_info!(
            "capture_host",
            "scoreboard_false_open_suspect",
            "scoreboard panel check passed but the read found no portrait",
            opening = suspect.opening,
            opening_age_ms = suspect.opening_age_ms,
            since_previous_opening_ms = suspect.since_previous_opening_ms,
            reads_in_opening = suspect.reads_in_opening,
            hero_rows = suspect.hero_rows,
            rows_pass = suspect.rows_pass,
            rows_clear = suspect.rows_clear,
            // Joined strings: the logger drops array values.
            row_mean = join_csv(&suspect.row_mean),
            row_sd_x10 = join_csv(&suspect.row_sd_x10),
            row_rule = suspect.row_rule.join(","),
            game_clock_s = game_clock_s.unwrap_or(-1),
            suspects_emitted = self.scoreboard_suspect.emitted,
            suspects_suppressed = self.scoreboard_suspect.suppressed
        );
    }
}

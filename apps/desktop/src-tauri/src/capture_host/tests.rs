use super::*;
use kohbor_capture::STRUCTURAL_FAIL_FRAMES;
use kohbor_minimap_cv::Blob;
use serde_json::json;

static STATUS_TEST_GATE: Mutex<()> = Mutex::new(());

#[test]
fn topbar_read_context_requires_fresh_live_supported_enabled_capture() {
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    let live = GsiSnapshot {
        team: Some("radiant".to_owned()),
        session_epoch: Some(7),
        in_match: true,
        game_phase: Some(GamePhase::Live),
        age_ms: Some(kohbor_gsi::FRESH_MAX_AGE_MS),
        game_clock_s: Some(321),
        ..GsiSnapshot::default()
    };

    assert!(topbar_read_context(Some(output), Some(&live), 7, true, true).is_some());
    assert!(topbar_read_context(Some(output), Some(&live), 7, false, true).is_none());
    assert!(topbar_read_context(Some(output), Some(&live), 7, true, false).is_none());
    assert!(topbar_read_context(None, Some(&live), 7, true, true).is_none());

    for phase in [GamePhase::Draft, GamePhase::Pregame, GamePhase::PostGame] {
        let mut outside_live = live.clone();
        outside_live.game_phase = Some(phase);
        assert!(topbar_read_context(Some(output), Some(&outside_live), 7, true, true).is_none());
    }
    let mut stale = live.clone();
    stale.age_ms = Some(kohbor_gsi::FRESH_MAX_AGE_MS + 1);
    assert!(topbar_read_context(Some(output), Some(&stale), 7, true, true).is_none());
    let mut wrong_epoch = live.clone();
    wrong_epoch.session_epoch = Some(8);
    assert!(topbar_read_context(Some(output), Some(&wrong_epoch), 7, true, true).is_none());
    let mut no_live_match = live.clone();
    no_live_match.in_match = false;
    assert!(topbar_read_context(Some(output), Some(&no_live_match), 7, true, true).is_none());
    let mut unknown_team = live.clone();
    unknown_team.team = Some("unknown".to_owned());
    assert!(topbar_read_context(Some(output), Some(&unknown_team), 7, true, true).is_none());
    assert!(topbar_read_context(Some(output), None, 7, true, true).is_none());

    for unsupported in [
        OutputInfo {
            width: 2560,
            height: 1440,
            ..output
        },
        OutputInfo { dpi: 120, ..output },
    ] {
        assert!(topbar_read_context(Some(unsupported), Some(&live), 7, true, true).is_none());
    }
}

#[test]
fn capture_pairs_the_band_only_with_a_fresh_live_minimap_frame() {
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    let (profile, _) = kohbor_capture_native::profile_rect(&output).unwrap();
    let band = crate::topbar_cv::topbar_geometry(1920, 1080, 100)
        .unwrap()
        .band;
    let mut worker = worker_with_profile(Instant::now(), profile);
    worker.game_phase = Some(GamePhase::Live);
    worker.session_epoch = Some(7);
    worker.controller.as_mut().unwrap().validated = true;
    worker.source.topbar_occlusion_result = Some(false);
    worker
        .source
        .queue_sized_frame(profile.width, profile.height, 1);
    worker.source.queue_topbar_frame();
    let live = GsiSnapshot {
        team: Some("radiant".to_owned()),
        session_epoch: Some(7),
        in_match: true,
        game_phase: Some(GamePhase::Live),
        age_ms: Some(0),
        game_clock_s: Some(321),
        ..GsiSnapshot::default()
    };

    worker.capture_one(Instant::now(), 100, Some(&live));

    assert_eq!(worker.source.topbar_requests, [Some(band)]);
    assert_eq!(worker.source.pair_calls, 1);
    assert_eq!(
        worker.source.grab_calls, 1,
        "one frame acquisition serves both crops"
    );
    assert_eq!(worker.source.topbar_occlusion_checks.get(), 10);
    let draft = lock(&worker.draft);
    assert_eq!(draft.roster().slots[0].life_state.frame_generation, Some(1));
    assert_eq!(draft.roster().slots[0].life_state.session_epoch, Some(7));
    assert_eq!(draft.roster().slots[0].life_state.observed_at_ms, Some(100));
    drop(draft);
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);

    for (phase, age, unsupported) in [
        (GamePhase::Pregame, Some(0), false),
        (GamePhase::Live, Some(2_001), false),
        (GamePhase::Live, Some(0), true),
        (GamePhase::Draft, Some(0), false),
        (GamePhase::PostGame, Some(0), false),
    ] {
        let start = Instant::now();
        let mut worker = worker_with_profile(start, profile);
        worker.game_phase = Some(phase);
        worker.session_epoch = Some(7);
        worker.controller.as_mut().unwrap().validated = true;
        if unsupported {
            worker.output = Some(OutputInfo {
                width: 2560,
                height: 1440,
                ..output
            });
        }
        worker
            .source
            .queue_sized_frame(profile.width, profile.height, 2);
        let gsi = GsiSnapshot {
            team: Some("radiant".to_owned()),
            session_epoch: Some(7),
            in_match: phase == GamePhase::Live,
            game_phase: Some(phase),
            age_ms: age,
            ..GsiSnapshot::default()
        };
        worker.capture_one(start, 200, Some(&gsi));
        let expected = if game_phase_allows_capture(Some(phase)) {
            vec![None]
        } else {
            Vec::new()
        };
        assert_eq!(worker.source.topbar_requests, expected, "{phase:?}");
        assert_eq!(worker.source.topbar_occlusion_checks.get(), 0, "{phase:?}");
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }
}

#[test]
fn scoreboard_false_open_suspects_are_once_per_opening_spaced_capped_and_numbers_only() {
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let mut log = FalseOpenSuspectLog::default();
    log.bind(1);
    log.opened(at(0));
    assert!(log.admit(1, at(0)));
    assert!(!log.admit(1, at(5_000)), "one per opening");
    log.opened(at(1_000));
    assert!(!log.admit(2, at(1_000)), "within 2 s of the last one");
    assert_eq!(log.suppressed, 1);
    assert!(log.admit(3, at(2_000)));
    assert_eq!(
        log.previous_opening_at
            .map(|p| log.current_opening_at.unwrap() - p),
        Some(Duration::from_secs(1))
    );
    // Session cap.
    for opening in 4..400_u64 {
        log.admit(opening, at(opening * 2_000));
    }
    assert_eq!(log.emitted, FALSE_OPEN_SUSPECT_MAX);
    // A new session starts again.
    log.bind(2);
    assert_eq!((log.emitted, log.suppressed), (0, 0));
    assert!(log.admit(1, at(900_000)));

    let mut stats = [crate::scoreboard_reader::PanelRowStat::default(); SLOT_COUNT];
    stats[1].mean_sd = Some((35.4, 0.84));
    stats[2].mean_sd = Some((140.0, 30.0));
    let suspect = FalseOpenSuspect::new(
        &stats,
        7,
        0,
        1,
        Duration::from_millis(300),
        Some(Duration::from_millis(4_250)),
    );
    assert_eq!(suspect.row_mean[..3], [-1, 35, 140]);
    assert_eq!(suspect.row_sd_x10[..3], [-1, 8, 300]);
    assert_eq!(suspect.row_rule[..3], ["masked", "pass", "fail_mean_sd"]);
    assert_eq!((suspect.rows_pass, suspect.rows_clear), (1, 2));
    assert_eq!(
        (suspect.opening_age_ms, suspect.since_previous_opening_ms),
        (300, 4_250)
    );
}

#[test]
fn panel_strip_csv_is_per_row_mean_and_sd_x10_with_masked_rows() {
    let mut stats = [crate::scoreboard_reader::PanelRowStat::default(); SLOT_COUNT];
    stats[1].mean_sd = Some((35.4, 0.84));
    stats[9].mean_sd = Some((22.5, 0.0));
    let csv = PanelStripCsv::new(&stats);
    assert_eq!(csv.mean, "-1,35,-1,-1,-1,-1,-1,-1,-1,23");
    assert_eq!(csv.sd_x10, "-1,8,-1,-1,-1,-1,-1,-1,-1,0");
    assert_eq!(
        PanelStripCsv::default().mean,
        "",
        "malformed grab: empty fields"
    );
}

#[test]
fn scoreboard_gate_requires_live_or_pregame_fresh_and_bound_epoch() {
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    let live = GsiSnapshot {
        team: Some("dire".to_owned()),
        session_epoch: Some(7),
        in_match: true,
        game_phase: Some(GamePhase::Live),
        age_ms: Some(kohbor_gsi::FRESH_MAX_AGE_MS),
        ..GsiSnapshot::default()
    };
    let gate = |output: Option<OutputInfo>,
                gsi: Option<&GsiSnapshot>,
                active: bool,
                memory: Option<u64>,
                _complete: bool| {
        scoreboard_gate_failure(output, gsi, 7, active, memory).is_none()
    };
    assert!(gate(Some(output), Some(&live), true, Some(7), false));
    let pregame = GsiSnapshot {
        game_phase: Some(GamePhase::Pregame),
        ..live.clone()
    };
    assert!(gate(Some(output), Some(&pregame), true, Some(7), false));
    // Every opening is read: a complete roster does not stop the reader.
    assert!(gate(Some(output), Some(&live), true, Some(7), true));
    assert!(
        !gate(Some(output), Some(&live), false, Some(7), false),
        "inactive"
    );
    assert!(
        !gate(Some(output), Some(&live), true, None, false),
        "unbound memory"
    );
    assert!(
        !gate(Some(output), Some(&live), true, Some(6), false),
        "other epoch"
    );
    assert!(!gate(None, Some(&live), true, Some(7), false));
    assert!(!gate(Some(output), None, true, Some(7), false));
    for phase in [GamePhase::Draft, GamePhase::PostGame] {
        let outside = GsiSnapshot {
            game_phase: Some(phase),
            ..live.clone()
        };
        assert!(!gate(Some(output), Some(&outside), true, Some(7), false));
    }
    let not_in_match = GsiSnapshot {
        in_match: false,
        ..live.clone()
    };
    assert!(!gate(
        Some(output),
        Some(&not_in_match),
        true,
        Some(7),
        false
    ));
    let stale = GsiSnapshot {
        age_ms: Some(kohbor_gsi::FRESH_MAX_AGE_MS + 1),
        ..live.clone()
    };
    assert!(!gate(Some(output), Some(&stale), true, Some(7), false));
    let no_age = GsiSnapshot {
        age_ms: None,
        ..live.clone()
    };
    assert!(!gate(Some(output), Some(&no_age), true, Some(7), false));
    let other_epoch = GsiSnapshot {
        session_epoch: Some(8),
        ..live.clone()
    };
    assert!(!gate(
        Some(output),
        Some(&other_epoch),
        true,
        Some(7),
        false
    ));
    for unsupported in [
        OutputInfo {
            width: 2560,
            height: 1440,
            ..output
        },
        OutputInfo { dpi: 120, ..output },
    ] {
        assert!(!gate(Some(unsupported), Some(&live), true, Some(7), false));
    }
    // The diagnostic names the first failed condition.
    let reason = |gsi: &GsiSnapshot, active: bool, memory: Option<u64>| {
        scoreboard_gate_failure(Some(output), Some(gsi), 7, active, memory)
    };
    assert_eq!(reason(&live, true, Some(7)), None);
    assert_eq!(reason(&live, false, Some(7)), Some("capture_inactive"));
    assert_eq!(reason(&not_in_match, true, Some(7)), Some("in_match"));
    assert_eq!(reason(&stale, true, Some(7)), Some("gsi_stale"));
    assert_eq!(reason(&other_epoch, true, Some(7)), Some("epoch"));
    assert_eq!(reason(&live, true, Some(6)), Some("memory_epoch"));
    assert_eq!(
        scoreboard_gate_failure(Some(output), None, 7, true, Some(7)),
        Some("no_gsi")
    );
    assert_eq!(
        scoreboard_gate_failure(None, Some(&live), 7, true, Some(7)),
        Some("output")
    );
}

#[test]
fn scoreboard_read_shares_the_frame_fills_unknown_slots_and_holds_them() {
    use crate::scoreboard_reader::{portrait_rect, GRAB_RECT};
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    let (profile, _) = kohbor_capture_native::profile_rect(&output).unwrap();
    let band = crate::topbar_cv::topbar_geometry(1920, 1080, 100)
        .unwrap()
        .band;
    let start = Instant::now();
    let mut worker = worker_with_profile(start, profile);
    worker.game_phase = Some(GamePhase::Live);
    worker.session_epoch = Some(7);
    worker.controller.as_mut().unwrap().validated = true;
    worker.source.topbar_occlusion_result = Some(false);
    worker.draft_references = crate::draft_bar::tests::synthetic_matcher;
    let live = GsiSnapshot {
        team: Some("radiant".to_owned()),
        session_epoch: Some(7),
        in_match: true,
        game_phase: Some(GamePhase::Live),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };
    let read = live.clone();
    worker.gsi = GsiView::new(move || read.clone());
    lock(&worker.draft).observe(Some(7), false, false);
    let stride = GRAB_RECT.width as usize * 4;
    let board = |paint: &[(usize, u32)]| {
        let mut pixels = vec![24_u8; stride * GRAB_RECT.height as usize];
        for (slot, seed) in paint {
            let rect = portrait_rect(*slot);
            let local = Rect {
                x: rect.x - GRAB_RECT.x,
                y: rect.y - GRAB_RECT.y,
                ..rect
            };
            crate::draft_bar::tests::paint_reference_art(&mut pixels, stride, local, *seed);
        }
        pixels
    };

    let closed = || {
        // Textured terrain: no flat dark panel strip.
        let mut state = 0x1234_5678_u32;
        (0..stride * GRAB_RECT.height as usize / 4)
            .flat_map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let value = 40 + (state >> 25) as u8;
                [value, value, value, 255]
            })
            .collect::<Vec<u8>>()
    };
    let at = |ms: u64| start + Duration::from_millis(ms);
    let mut cycle = 0_u64;
    let mut sample = |worker: &mut CaptureHostWorker<
        FakeFrameSource,
        FakeCaptureAccess,
        FakeAnalyzer,
        FakeRisk,
        FakeEvents,
        MvpFrameHeaderCodec,
    >,
                      ms: u64,
                      pixels: Option<Vec<u8>>| {
        cycle += 1;
        worker
            .source
            .queue_sized_frame(profile.width, profile.height, cycle);
        match pixels {
            Some(pixels) => worker.source.paired_frames.push_back(pixels),
            None => worker.source.queue_topbar_frame(),
        }
        worker.capture_one(at(ms), ms, Some(&live));
        *worker.source.topbar_requests.last().unwrap()
    };

    // First sample: the panel is open but one sample is not an opening. References for hero
    // identity are requested in the background; sampling does not wait for them.
    assert_eq!(
        sample(&mut worker, 0, Some(board(&[(5, 1), (7, 2)]))),
        Some(GRAB_RECT)
    );
    assert_eq!(worker.source.grab_calls, 1, "one acquisition per cycle");
    assert_eq!(worker.scoreboard.snapshot().unwrap().reads_total, 0);
    for _ in 0..400 {
        worker.poll_scoreboard_references();
        if lock(&worker.draft).scoreboard_matcher().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(lock(&worker.draft).scoreboard_matcher().is_some());
    assert!(worker.scoreboard_buffer.is_empty(), "pixels are not kept");

    // Within the sample interval the frame serves the top bar.
    assert_eq!(sample(&mut worker, 100, None), Some(band));

    // Second consecutive open sample: the opening edge, read at once.
    assert_eq!(
        sample(&mut worker, 300, Some(board(&[(5, 1), (7, 2)]))),
        Some(GRAB_RECT)
    );
    {
        let draft = lock(&worker.draft);
        let slots = &draft.roster().slots;
        assert_eq!(
            slots[5].hero.value.as_deref(),
            Some("npc_dota_hero_synthetic_one")
        );
        assert_eq!(slots[5].hero.source, "scoreboard");
        assert_eq!(
            slots[7].hero.value.as_deref(),
            Some("npc_dota_hero_synthetic_two")
        );
        assert!(slots
            .iter()
            .enumerate()
            .all(|(slot, p)| [5, 7].contains(&slot) || p.hero.value.is_none()));
    }
    assert!(worker.scoreboard_buffer.is_empty(), "pixels are not kept");
    let snapshot = worker.scoreboard.snapshot().unwrap().clone();
    assert_eq!(
        (
            snapshot.epoch,
            snapshot.reads_total,
            snapshot.openings_total
        ),
        (7, 1, 1)
    );
    assert!(snapshot.panel_open);
    let hero5 = snapshot.slots[5].hero.clone().unwrap();
    assert_eq!(hero5.value, "npc_dota_hero_synthetic_one");
    assert_eq!(hero5.observed_at, at(300));
    assert!(snapshot.slots[0].hero.is_none());
    // Only 2 portraits were accepted (fewer than CONFIRM_MIN_HERO_ROWS): an unconfirmed read.
    // Its indicator fields (dark Aghanim on the flat rows) are read and counted but not
    // stored (owner 2026-12-11); the confirmed path is covered in `scoreboard_reader`.
    assert!(snapshot.slots[0].aghs_scepter.is_none());
    assert!(snapshot.slots[0].talents_learned.is_none());
    assert!(snapshot.slots[0].ult_ready.is_none() && snapshot.slots[0].level.is_none());

    // Still open: sampled, but not read again before the refresh about 1 s after the edge.
    assert_eq!(
        sample(&mut worker, 600, Some(board(&[(5, 2)]))),
        Some(GRAB_RECT)
    );
    assert_eq!(worker.scoreboard.snapshot().unwrap().reads_total, 1);
    // The refresh: a different reading for held slot 5 is a conflict, the hold stays and
    // the snapshot hero keeps its older observation (age grows).
    assert_eq!(
        sample(&mut worker, 1300, Some(board(&[(5, 2)]))),
        Some(GRAB_RECT)
    );
    let snapshot = worker.scoreboard.snapshot().unwrap().clone();
    assert_eq!(snapshot.reads_total, 2);
    assert_eq!(
        lock(&worker.draft).roster().slots[5].hero.value.as_deref(),
        Some("npc_dota_hero_synthetic_one")
    );
    assert_eq!(
        snapshot.slots[5].hero.as_ref().unwrap().observed_at,
        at(300)
    );
    assert_eq!(
        snapshot.last_read_age(at(1500)),
        Some(Duration::from_millis(200))
    );

    // Two closed samples close it; the next opening is read again (roster state does not
    // matter).
    sample(&mut worker, 1600, Some(closed()));
    sample(&mut worker, 1900, Some(closed()));
    assert!(!worker.scoreboard.snapshot().unwrap().panel_open);
    sample(&mut worker, 2200, Some(board(&[(5, 1), (7, 2)])));
    sample(&mut worker, 2500, Some(board(&[(5, 1), (7, 2)])));
    let snapshot = worker.scoreboard.snapshot().unwrap().clone();
    assert_eq!((snapshot.reads_total, snapshot.openings_total), (3, 2));
    assert_eq!(
        snapshot.slots[5].hero.as_ref().unwrap().observed_at,
        at(2500)
    );

    // A window over Radiant row 0 only (the Dire player's enemy timers strip): the region is
    // still grabbed, the panel is still detected (9 rows) and row 0 abstains.
    sample(&mut worker, 2800, Some(closed()));
    sample(&mut worker, 3100, Some(closed()));
    assert!(!worker.scoreboard.snapshot().unwrap().panel_open);
    for ms in [3400, 3700] {
        worker
            .source
            .topbar_occlusion_results
            .borrow_mut()
            .extend([Some(true), Some(true)].into_iter().chain([Some(false); 9]));
        assert_eq!(
            sample(&mut worker, ms, Some(board(&[(5, 1), (7, 2)]))),
            Some(GRAB_RECT)
        );
    }
    let snapshot = worker.scoreboard.snapshot().unwrap().clone();
    assert!(
        snapshot.panel_open,
        "opened within two samples despite the strip"
    );
    assert_eq!((snapshot.reads_total, snapshot.openings_total), (4, 3));
    let observed = |slot: usize| {
        snapshot.slots[slot]
            .aghs_scepter
            .as_ref()
            .map(|o| o.observed_at)
    };
    // Every read here is unconfirmed (2 portraits), so no indicator was ever stored.
    assert_eq!(observed(0), None, "the occluded row stays unknown");
    assert_eq!(observed(1), None, "unconfirmed reads store no indicator");

    // The panel flag clears at once when the GSI context ends, and when samples stop.
    let mut ended = live.clone();
    ended.game_phase = Some(GamePhase::PostGame);
    worker.scoreboard_watchdog(at(3750), Some(&ended));
    assert!(!worker.scoreboard.snapshot().unwrap().panel_open);
    for ms in [4000, 4300] {
        sample(&mut worker, ms, Some(board(&[(5, 1)])));
    }
    assert!(worker.scoreboard.snapshot().unwrap().panel_open);
    worker.scoreboard_watchdog(at(5000), Some(&live));
    assert!(
        worker.scoreboard.snapshot().unwrap().panel_open,
        "a sample 700 ms ago is not stale"
    );
    worker.scoreboard_watchdog(at(5400), Some(&live));
    assert!(
        !worker.scoreboard.snapshot().unwrap().panel_open,
        "no sample for over 1 s"
    );
    let mut next_epoch = live.clone();
    next_epoch.session_epoch = Some(8);
    for ms in [5700, 6000] {
        sample(&mut worker, ms, Some(board(&[(5, 1)])));
    }
    assert!(worker.scoreboard.snapshot().unwrap().panel_open);
    worker.scoreboard_watchdog(at(6010), Some(&next_epoch));
    assert!(
        !worker.scoreboard.snapshot().unwrap().panel_open,
        "another epoch clears the flag"
    );

    // Unknown occlusion, or too few unoccluded rows for the panel check: no grab, and a
    // closed sample is fed instead.
    for ms in [6300, 6600] {
        sample(&mut worker, ms, Some(board(&[(5, 1)])));
    }
    assert!(worker.scoreboard.snapshot().unwrap().panel_open);
    worker.source.topbar_occlusion_result = Some(true);
    assert_ne!(sample(&mut worker, 6900, None), Some(GRAB_RECT));
    assert_ne!(sample(&mut worker, 7200, None), Some(GRAB_RECT));
    assert!(
        !worker.scoreboard.snapshot().unwrap().panel_open,
        "two unreadable samples close it"
    );
    worker.source.topbar_occlusion_result = None;
    assert_ne!(sample(&mut worker, 7500, None), Some(GRAB_RECT));

    // Diagnostics count every skip, also when the sampler is never reached, and reset
    // after each 5 s line (and outside Live).
    let diag = &worker.scoreboard_diag;
    assert!(diag.samples_attempted >= 1 && diag.samples_taken >= 1);
    let count = |worker: &CaptureHostWorker<_, _, _, _, _, _>, name: &str| {
        worker
            .scoreboard_diag
            .skipped
            .iter()
            .find(|(reason, _)| *reason == name)
            .map_or(0, |(_, n)| *n)
    };
    assert!(count(&worker, "occlusion_unknown") >= 1);
    assert!(count(&worker, "rows_occluded") >= 2);
    worker.scoreboard_diag = ScoreboardDiag::default();
    worker.scoreboard_watchdog(at(8000), Some(&live));
    worker.scoreboard_watchdog(at(8100), Some(&live));
    assert_eq!(count(&worker, "not_reached"), 2);
    worker.scoreboard_watchdog(at(13_100), Some(&live));
    assert_eq!(count(&worker, "not_reached"), 0, "emitted and reset");
    assert_eq!(worker.scoreboard_diag.window_started, Some(at(13_100)));
    worker.scoreboard_watchdog(at(13_200), Some(&ended));
    assert!(worker.scoreboard_diag.window_started.is_none());

    // A new session epoch clears the snapshot.
    assert!(worker.scoreboard.bind(8));
    assert_eq!(worker.scoreboard.snapshot().unwrap().reads_total, 0);
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

/// Owner 2026-12-11 (clip_0006 / log 06:14:29.447Z): a read that falls due on a frame whose
/// own panel check fails (the panel already closed, debounce not yet ended) is skipped and
/// counted, and taken on the next passing frame.
#[test]
fn scoreboard_read_due_on_a_closed_frame_is_skipped_and_taken_on_the_next_open_one() {
    use crate::scoreboard_reader::{portrait_rect, GRAB_RECT};
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    let (profile, _) = kohbor_capture_native::profile_rect(&output).unwrap();
    let start = Instant::now();
    let mut worker = worker_with_profile(start, profile);
    worker.game_phase = Some(GamePhase::Live);
    worker.session_epoch = Some(7);
    worker.controller.as_mut().unwrap().validated = true;
    worker.source.topbar_occlusion_result = Some(false);
    worker.draft_references = crate::draft_bar::tests::synthetic_matcher;
    let live = GsiSnapshot {
        team: Some("radiant".to_owned()),
        session_epoch: Some(7),
        in_match: true,
        game_phase: Some(GamePhase::Live),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };
    let read = live.clone();
    worker.gsi = GsiView::new(move || read.clone());
    lock(&worker.draft).observe(Some(7), false, false);
    let stride = GRAB_RECT.width as usize * 4;
    let board = || {
        let mut pixels = vec![24_u8; stride * GRAB_RECT.height as usize];
        let rect = portrait_rect(5);
        let local = Rect {
            x: rect.x - GRAB_RECT.x,
            y: rect.y - GRAB_RECT.y,
            ..rect
        };
        crate::draft_bar::tests::paint_reference_art(&mut pixels, stride, local, 1);
        pixels
    };
    let closed = || {
        let mut state = 0x1234_5678_u32;
        (0..stride * GRAB_RECT.height as usize / 4)
            .flat_map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let value = 40 + (state >> 25) as u8;
                [value, value, value, 255]
            })
            .collect::<Vec<u8>>()
    };
    let at = |ms: u64| start + Duration::from_millis(ms);
    let mut cycle = 0_u64;
    let mut sample = |worker: &mut CaptureHostWorker<
        FakeFrameSource,
        FakeCaptureAccess,
        FakeAnalyzer,
        FakeRisk,
        FakeEvents,
        MvpFrameHeaderCodec,
    >,
                      ms: u64,
                      pixels: Vec<u8>| {
        cycle += 1;
        worker
            .source
            .queue_sized_frame(profile.width, profile.height, cycle);
        worker.source.paired_frames.push_back(pixels);
        worker.capture_one(at(ms), ms, Some(&live));
    };
    let reads = |worker: &CaptureHostWorker<_, _, _, _, _, _>| {
        worker.scoreboard.snapshot().unwrap().reads_total
    };

    // Opening edge at 300 ms: read on that (passing) frame, exactly as before.
    sample(&mut worker, 0, board());
    sample(&mut worker, 300, board());
    assert_eq!(reads(&worker), 1);
    assert_eq!(worker.scoreboard_diag.reads_skipped_frame_closed, 0);
    // 1300 ms: the refresh is due but the frame fails the panel check. Still open (one
    // failing sample), no read, counted once.
    sample(&mut worker, 1300, closed());
    assert!(worker.scoreboard.snapshot().unwrap().panel_open);
    assert_eq!(reads(&worker), 1, "no read on a closed frame");
    assert_eq!(worker.scoreboard_diag.reads_skipped_frame_closed, 1);
    assert!(worker.scoreboard_buffer.is_empty(), "pixels are not kept");
    // 1600 ms: the next passing frame takes the refresh that stayed due.
    sample(&mut worker, 1600, board());
    assert_eq!(reads(&worker), 2);
    assert_eq!(
        worker.scoreboard.snapshot().unwrap().last_read_at,
        Some(at(1600))
    );
    // Two failing frames: the first is not due (the refresh was taken), the second closes.
    sample(&mut worker, 1900, closed());
    sample(&mut worker, 2200, closed());
    assert!(!worker.scoreboard.snapshot().unwrap().panel_open);
    assert_eq!(reads(&worker), 2);
    assert_eq!(worker.scoreboard_diag.reads_skipped_frame_closed, 1);
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn capture_pause_and_invalidation_skip_topbar_pairing() {
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    let (profile, _) = kohbor_capture_native::profile_rect(&output).unwrap();
    for paused in [true, false] {
        let start = Instant::now();
        let mut worker = worker_with_profile(start, profile);
        worker.game_phase = Some(GamePhase::Live);
        worker.session_epoch = Some(7);
        worker.controller.as_mut().unwrap().validated = true;
        worker.paused = paused;
        worker.user_invalidated = !paused;
        worker
            .source
            .queue_sized_frame(profile.width, profile.height, 1);
        let gsi = GsiSnapshot {
            team: Some("radiant".to_owned()),
            session_epoch: Some(7),
            in_match: true,
            game_phase: Some(GamePhase::Live),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        };
        worker.capture_one(start, 0, Some(&gsi));
        assert!(worker.source.topbar_requests.is_empty());
        assert_eq!(worker.source.topbar_occlusion_checks.get(), 0);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }
}

#[test]
fn topbar_occlusion_is_applied_per_slot_and_remains_unknown() {
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    let (profile, _) = kohbor_capture_native::profile_rect(&output).unwrap();
    let start = Instant::now();
    let mut worker = worker_with_profile(start, profile);
    worker.game_phase = Some(GamePhase::Live);
    worker.session_epoch = Some(7);
    worker.controller.as_mut().unwrap().validated = true;
    *worker.source.topbar_occlusion_results.borrow_mut() =
        (0..10).map(|slot| Some(slot == 4)).collect();
    worker
        .source
        .queue_sized_frame(profile.width, profile.height, 1);
    worker.source.queue_topbar_frame();
    let gsi = GsiSnapshot {
        team: Some("radiant".to_owned()),
        session_epoch: Some(7),
        in_match: true,
        game_phase: Some(GamePhase::Live),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };

    worker.capture_one(start, 100, Some(&gsi));

    let draft = lock(&worker.draft);
    assert_eq!(draft.roster().slots[4].life_state.reason, Some("occluded"));
    assert_ne!(draft.roster().slots[3].life_state.reason, Some("occluded"));
    drop(draft);
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

fn test_config_dir(name: &str) -> PathBuf {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    std::env::temp_dir().join(format!(
        "kohbor-capture-config-{}-{name}-{nonce}",
        std::process::id()
    ))
}

#[derive(Clone)]
struct FakeFrameSource {
    output: Option<OutputInfo>,
    profile: Option<(Rect, String)>,
    window: Option<Rect>,
    gpu_local: Option<u64>,
    open_error: Option<OpenError>,
    opened: bool,
    open_calls: usize,
    grabs: VecDeque<(Grab, Vec<u8>)>,
    paired_frames: VecDeque<Vec<u8>>,
    grabbed_rects: Vec<Rect>,
    topbar_requests: Vec<Option<Rect>>,
    grab_calls: usize,
    pair_calls: usize,
    grab_buffer_addresses: Vec<usize>,
    grab_buffer_capacities_on_entry: Vec<usize>,
    after_grab: Option<Arc<dyn Fn() + Send + Sync>>,
    occlusion_result: Option<bool>,
    occlusion_checks: std::cell::Cell<usize>,
    topbar_occlusion_result: Option<bool>,
    topbar_occlusion_results: std::cell::RefCell<VecDeque<Option<bool>>>,
    topbar_occlusion_checks: std::cell::Cell<usize>,
}

impl FakeFrameSource {
    fn supported() -> Self {
        Self {
            output: Some(OutputInfo {
                output_id: 4,
                width: 1920,
                height: 1080,
                dpi: 96,
            }),
            profile: Some((
                Rect {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                },
                "fake-profile".to_owned(),
            )),
            window: Some(Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            }),
            gpu_local: None,
            open_error: None,
            opened: false,
            open_calls: 0,
            grabs: VecDeque::new(),
            paired_frames: VecDeque::new(),
            grabbed_rects: Vec::new(),
            topbar_requests: Vec::new(),
            grab_calls: 0,
            pair_calls: 0,
            grab_buffer_addresses: Vec::new(),
            grab_buffer_capacities_on_entry: Vec::new(),
            after_grab: None,
            occlusion_result: None,
            occlusion_checks: std::cell::Cell::new(0),
            topbar_occlusion_result: None,
            topbar_occlusion_results: std::cell::RefCell::new(VecDeque::new()),
            topbar_occlusion_checks: std::cell::Cell::new(0),
        }
    }

    fn queue_frame(&mut self, sequence: u64) {
        self.grabs.push_back((
            Grab::Frame {
                width: 1,
                height: 1,
                stride: 4,
                acquired_us: sequence * 1000,
            },
            vec![sequence as u8, 2, 3, 255],
        ));
    }

    fn queue_sized_frame(&mut self, width: u32, height: u32, sequence: u64) {
        let stride = width.saturating_mul(4);
        let len = usize::try_from(height)
            .ok()
            .and_then(|height| height.checked_mul(stride as usize))
            .unwrap_or_default();
        self.grabs.push_back((
            Grab::Frame {
                width,
                height,
                stride,
                acquired_us: sequence.saturating_mul(1000),
            },
            vec![sequence as u8; len],
        ));
    }

    fn queue_topbar_frame(&mut self) {
        let bytes = (crate::topbar_cv::BAND_WIDTH * crate::topbar_cv::BAND_HEIGHT * 4) as usize;
        self.paired_frames.push_back(vec![0; bytes]);
    }
}

impl FrameSource for FakeFrameSource {
    fn open(&mut self) -> Result<(), OpenError> {
        self.open_calls += 1;
        if let Some(error) = self.open_error.clone() {
            return Err(error);
        }
        self.opened = true;
        Ok(())
    }

    fn output(&self) -> Option<OutputInfo> {
        self.opened.then_some(self.output).flatten()
    }

    fn profile_rect(&self, _output: &OutputInfo) -> Option<(Rect, String)> {
        self.profile.clone()
    }

    fn game_window(&self) -> Option<Rect> {
        self.window
    }

    fn output_screen_rect(&self) -> Option<Rect> {
        self.output.map(|output| Rect {
            x: 0,
            y: 0,
            width: output.width,
            height: output.height,
        })
    }

    fn crop_occluded(&self, _rect: Rect) -> Option<bool> {
        self.occlusion_checks.set(self.occlusion_checks.get() + 1);
        self.occlusion_result
    }

    fn topbar_crop_occluded(&self, _rect: Rect) -> Option<bool> {
        self.topbar_occlusion_checks
            .set(self.topbar_occlusion_checks.get() + 1);
        self.topbar_occlusion_results
            .borrow_mut()
            .pop_front()
            .unwrap_or(self.topbar_occlusion_result)
    }

    // The fake scripts both secondary-crop occlusion queries from the same queue.
    fn scoreboard_crop_occluded(&self, rect: Rect) -> Option<bool> {
        self.topbar_crop_occluded(rect)
    }

    fn grab(&mut self, rect: Rect, _timeout_ms: u32, out: &mut Vec<u8>) -> Grab {
        self.grab_calls += 1;
        self.grabbed_rects.push(rect);
        let Some((result, pixels)) = self.grabs.pop_front() else {
            return Grab::Timeout;
        };
        if matches!(result, Grab::Frame { .. }) {
            self.grab_buffer_capacities_on_entry.push(out.capacity());
            out.extend_from_slice(&pixels);
            self.grab_buffer_addresses.push(out.as_ptr() as usize);
        }
        if let Some(hook) = self.after_grab.take() {
            hook();
        }
        result
    }

    fn grab_pair(
        &mut self,
        primary: Rect,
        secondary: Option<Rect>,
        timeout_ms: u32,
        primary_out: &mut Vec<u8>,
        secondary_out: &mut Vec<u8>,
    ) -> (Grab, Option<Grab>) {
        self.pair_calls += 1;
        self.topbar_requests.push(secondary);
        let primary_result = self.grab(primary, timeout_ms, primary_out);
        let acquired_us = match &primary_result {
            Grab::Frame { acquired_us, .. } => *acquired_us,
            _ => return (primary_result, None),
        };
        let Some(secondary) = secondary else {
            return (primary_result, None);
        };
        self.grabbed_rects.push(secondary);
        let Some(pixels) = self.paired_frames.pop_front() else {
            return (primary_result, None);
        };
        secondary_out.extend_from_slice(&pixels);
        (
            primary_result,
            Some(Grab::Frame {
                width: secondary.width,
                height: secondary.height,
                stride: secondary.width.saturating_mul(4),
                acquired_us,
            }),
        )
    }

    fn gpu_local_bytes(&self) -> Option<u64> {
        self.gpu_local
    }

    fn close(&mut self) {
        self.opened = false;
    }
}

struct FakeCaptureAccess {
    reject_begin: bool,
    epoch: u64,
    generation: u64,
    validated: bool,
    invalidated: bool,
    unsupported: bool,
    lost: bool,
    structural_passes: u32,
    structural_failures: u32,
    last_healthy_ms: Option<u64>,
}

impl FakeCaptureAccess {
    fn unvalidated(epoch: u64) -> Self {
        Self {
            reject_begin: false,
            epoch,
            generation: 0,
            validated: false,
            invalidated: false,
            unsupported: false,
            lost: false,
            structural_passes: 0,
            structural_failures: 0,
            last_healthy_ms: None,
        }
    }
}

impl CaptureAccess for FakeCaptureAccess {
    fn new(session_epoch: u64) -> Self {
        Self::unvalidated(session_epoch)
    }

    fn set_session_epoch(&mut self, epoch: u64) {
        self.epoch = epoch;
    }

    fn begin(&mut self, _environment: Environment, _rect: Rect, _profile: String) -> bool {
        if self.reject_begin {
            return false;
        }
        self.generation += 1;
        self.validated = false;
        self.invalidated = false;
        self.unsupported = false;
        self.structural_passes = 0;
        self.structural_failures = 0;
        true
    }

    fn observe_environment(&mut self, _environment: &Environment) {}

    fn structural_frame(&mut self, passed: bool) {
        if self.validated {
            if passed {
                self.structural_failures = 0;
            } else {
                self.structural_failures = self.structural_failures.saturating_add(1);
                if self.structural_failures >= STRUCTURAL_FAIL_FRAMES {
                    self.validated = false;
                    self.lost = true;
                    self.generation += 1;
                }
            }
        } else if passed {
            self.structural_passes = self
                .structural_passes
                .saturating_add(1)
                .min(STRUCTURAL_PASS_FRAMES);
        } else {
            self.structural_passes = 0;
        }
    }

    fn confirm_profile(&mut self, _now_ms: u64) -> bool {
        if self.structural_passes < 30 || self.invalidated {
            return false;
        }
        self.validated = true;
        true
    }

    fn generation(&self) -> Option<u64> {
        (self.generation != 0).then_some(self.generation)
    }

    fn admit(&mut self, header: &FrameHeader, now_ms: u64) -> Result<(), Reject> {
        if header.session_epoch != self.epoch {
            return Err(Reject::WrongSession);
        }
        if !self.validated || self.invalidated || self.unsupported {
            return Err(Reject::NotValidated);
        }
        if header.acquired_at_ms > now_ms {
            return Err(Reject::OutOfOrder);
        }
        self.lost = false;
        self.last_healthy_ms = Some(header.acquired_at_ms);
        Ok(())
    }

    fn record_cycle(&mut self, now_ms: u64, outcome: CycleOutcome) {
        match outcome {
            CycleOutcome::HealthyTimeout => self.last_healthy_ms = Some(now_ms),
            CycleOutcome::AccessLost => {
                self.lost = true;
                self.validated = false;
                self.invalidated = true;
                self.generation += 1;
                self.last_healthy_ms = None;
            }
            CycleOutcome::Failed => {}
            CycleOutcome::Unsupported => self.unsupported = true,
        }
    }

    fn phase(&self, now_ms: u64) -> CapturePhase {
        if self.unsupported || self.invalidated {
            return CapturePhase::Unsupported;
        }
        if self.lost {
            return CapturePhase::Lost;
        }
        if !self.validated {
            return CapturePhase::Calibrating;
        }
        match self.last_healthy_ms.and_then(|at| now_ms.checked_sub(at)) {
            None => CapturePhase::CoverageUnavailable,
            Some(age) if age > 5000 => CapturePhase::CoverageUnavailable,
            Some(age) if age > 2000 => CapturePhase::Stale,
            Some(_) => CapturePhase::Live,
        }
    }

    fn coverage(&self, now_ms: u64) -> Coverage {
        match self.phase(now_ms) {
            CapturePhase::Live | CapturePhase::Lite => Coverage::Valid,
            CapturePhase::Stale => Coverage::Stale,
            _ => Coverage::Unavailable,
        }
    }

    fn crop_visible(&self) -> bool {
        self.validated && !self.invalidated && !self.unsupported
    }

    fn invalidate_user(&mut self, _now_ms: u64) {
        self.invalidated = true;
        self.unsupported = true;
        self.validated = false;
        self.generation += 1;
    }

    fn calibration_phase(&self) -> CalibrationPhase {
        if self.validated {
            CalibrationPhase::Validated
        } else if self.invalidated {
            CalibrationPhase::RecalibrationNeeded
        } else {
            CalibrationPhase::Calibrating
        }
    }
}

#[derive(Default)]
struct FakeAnalyzer {
    calls: usize,
    input_sizes: Vec<(u32, u32, u32)>,
    input_first_bytes: Vec<Option<u8>>,
    structural_calls: usize,
    structural_input_sizes: Vec<(u32, u32, u32)>,
    structural_modes: Vec<StructuralMode>,
    structural_results: VecDeque<bool>,
}

impl FrameAnalyzer for FakeAnalyzer {
    fn structural_check(
        &mut self,
        _bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        mode: StructuralMode,
    ) -> bool {
        self.structural_calls += 1;
        self.structural_input_sizes.push((width, height, stride));
        self.structural_modes.push(mode);
        self.structural_results.pop_front().unwrap_or(true)
    }

    fn analyze(
        &mut self,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        _enemy: Option<Team>,
    ) -> PixelReport {
        self.calls += 1;
        self.input_sizes.push((width, height, stride));
        self.input_first_bytes.push(bgra.first().copied());
        PixelReport {
            structural_ok: true,
            enemy_blobs: vec![Blob {
                x_milli: 500,
                y_milli: 500,
                area: 4,
            }],
        }
    }
}

struct FakeFrameProposer {
    proposals: Arc<Mutex<VecDeque<Option<FrameProposal>>>>,
    inputs: Arc<Mutex<Vec<(u32, u32, u32)>>>,
}

impl Default for FakeFrameProposer {
    fn default() -> Self {
        Self {
            proposals: Arc::new(Mutex::new(VecDeque::new())),
            inputs: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl FrameProposer for FakeFrameProposer {
    fn propose(
        &mut self,
        _bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
    ) -> Option<FrameProposal> {
        lock(&self.inputs).push((width, height, stride));
        lock(&self.proposals).pop_front().flatten()
    }
}

#[derive(Clone)]
struct FakeRisk {
    seen_visible: Arc<Mutex<Vec<Option<u8>>>>,
    seen_gsi_events: Arc<Mutex<Vec<Vec<&'static str>>>>,
    seen_coverage: Arc<Mutex<Vec<Coverage>>>,
}

impl RiskAccess for FakeRisk {
    fn tick(&mut self, input: &TickInput) -> RiskOutput {
        lock(&self.seen_visible).push(input.visible);
        lock(&self.seen_gsi_events).push(input.gsi_events.clone());
        lock(&self.seen_coverage).push(input.coverage);
        RiskOutput {
            meter: if input.own.is_some() {
                Meter::Level(1)
            } else {
                Meter::Unknown
            },
            gsi_source: input.own.is_some(),
            vision_source: input.visible.is_some(),
            visible: input.visible,
            baseline: None,
            events: Vec::new(),
        }
    }
}

#[derive(Clone)]
struct FakeEvents(Arc<Mutex<Vec<(String, Value)>>>);

impl EventSink for FakeEvents {
    fn emit_value(&self, event: &str, value: Value) {
        lock(&self.0).push((event.to_owned(), value));
    }
}

#[derive(Default)]
struct FakeFrameSink {
    messages: Vec<Vec<u8>>,
    fail: bool,
}

impl FrameSink for FakeFrameSink {
    fn send_raw(&mut self, bytes: &[u8]) -> Result<bool, ()> {
        if self.fail {
            return Err(());
        }
        self.messages.push(bytes.to_vec());
        Ok(true)
    }
}

fn fake_worker(
    source: FakeFrameSource,
    capture_enabled: bool,
    now: Instant,
    events: FakeEvents,
) -> CaptureHostWorker<
    FakeFrameSource,
    FakeCaptureAccess,
    FakeAnalyzer,
    FakeRisk,
    FakeEvents,
    MvpFrameHeaderCodec,
> {
    let mut worker = CaptureHostWorker::new(
        source,
        WorkerServices {
            analyzer: FakeAnalyzer::default(),
            risk: FakeRisk {
                seen_visible: Arc::new(Mutex::new(Vec::new())),
                seen_gsi_events: Arc::new(Mutex::new(Vec::new())),
                seen_coverage: Arc::new(Mutex::new(Vec::new())),
            },
            events,
            header_codec: MvpFrameHeaderCodec,
            gsi: GsiView::new(|| GsiSnapshot {
                game_phase: Some(GamePhase::Pregame),
                ..GsiSnapshot::default()
            }),
            resources: ResourceView::new(ResourceSample::default),
            capture_enabled,
            config: Arc::new(CaptureConfigStore::open(test_config_dir("worker"))),
            proposer: Box::new(FakeFrameProposer::default()),
        },
        now,
    );
    // Existing frame/controller fixtures represent capture during an eligible phase.
    worker.game_phase = Some(GamePhase::Pregame);
    worker
}

fn calibrating_worker(
    now: Instant,
    frame_count: usize,
    structural_results: impl IntoIterator<Item = bool>,
) -> CaptureHostWorker<
    FakeFrameSource,
    FakeCaptureAccess,
    FakeAnalyzer,
    FakeRisk,
    FakeEvents,
    MvpFrameHeaderCodec,
> {
    let mut source = FakeFrameSource::supported();
    for sequence in 1..=frame_count {
        source.queue_frame(sequence as u64);
    }
    source.opened = true;
    let mut worker = fake_worker(source, true, now, events());
    worker.source_open = true;
    worker.output = Some(OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    });
    let rect = Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };
    worker.profile_rect = Some(rect);
    worker.session_epoch = Some(7);
    let mut controller = FakeCaptureAccess::unvalidated(7);
    controller.begin(
        Environment {
            output: kohbor_capture::OutputGeometry {
                output_id: 4,
                width: 1920,
                height: 1080,
                dpi: 96,
            },
            monitor_id: 4,
            window_rect: Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            minimap_layout: "fake-profile".to_owned(),
        },
        rect,
        "fake-profile".to_owned(),
    );
    worker.controller = Some(controller);
    worker.analyzer.structural_results = structural_results.into_iter().collect();
    worker
}

fn worker_with_profile(
    now: Instant,
    profile: Rect,
) -> CaptureHostWorker<
    FakeFrameSource,
    FakeCaptureAccess,
    FakeAnalyzer,
    FakeRisk,
    FakeEvents,
    MvpFrameHeaderCodec,
> {
    let mut source = FakeFrameSource::supported();
    source.profile = Some((profile, "fake-profile".to_owned()));
    source.opened = true;
    let mut worker = fake_worker(source, true, now, events());
    worker.source_open = true;
    worker.output = Some(OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    });
    let gsi = GsiSnapshot {
        session_epoch: Some(7),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };
    worker.refresh_capture_profile(now, 0, Some(&gsi));
    worker
}

fn events() -> FakeEvents {
    FakeEvents(Arc::new(Mutex::new(Vec::new())))
}

fn phase_source() -> FakeFrameSource {
    let mut source = FakeFrameSource::supported();
    source.profile.as_mut().unwrap().0.width = 64;
    source.profile.as_mut().unwrap().0.height = 64;
    source
}

fn install_game_phase(
    worker: &mut CaptureHostWorker<
        FakeFrameSource,
        FakeCaptureAccess,
        FakeAnalyzer,
        FakeRisk,
        FakeEvents,
        MvpFrameHeaderCodec,
    >,
    phase: Option<GamePhase>,
) -> Arc<Mutex<Option<GamePhase>>> {
    let phase = Arc::new(Mutex::new(phase));
    let feed = phase.clone();
    worker.gsi = GsiView::new(move || GsiSnapshot {
        game_phase: *lock(&feed),
        session_epoch: Some(7),
        age_ms: Some(0),
        team: Some("radiant".to_owned()),
        ..GsiSnapshot::default()
    });
    phase
}

fn latest_capture_status(events: &FakeEvents) -> Value {
    lock(&events.0)
        .iter()
        .rev()
        .find(|(event, _)| event == "capture://status")
        .expect("worker emits capture status")
        .1
        .clone()
}

fn clean_occlusion_worker(start: Instant) -> Fix2Worker {
    let mut worker = fix2_worker(start);
    fix2_assert_revalidated(&mut worker, start, 0, 0);
    worker
}

fn occlude(worker: &mut Fix2Worker, start: Instant) {
    worker.source.occlusion_result = Some(true);
    worker.cycle_at(start + Duration::from_millis(1100), 1100);
}

#[test]
fn occlusion_stops_grabs_and_keeps_the_last_clean_admission() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = clean_occlusion_worker(start);
    let clean = worker.latest_admitted.read().unwrap();
    let grabs = worker.source.grabbed_rects.len();
    worker
        .source
        .queue_sized_frame(DEFAULT_PROFILE_SIDE, DEFAULT_PROFILE_SIDE, 99);

    occlude(&mut worker, start);

    assert_eq!(worker.source.grabbed_rects.len(), grabs);
    assert_eq!(worker.latest_admitted.read().unwrap().header, clean.header);
}

#[test]
fn occlusion_blocks_publication_even_without_a_prior_send() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = clean_occlusion_worker(start);
    occlude(&mut worker, start);
    // A subscriber without any prior send must not receive the held frame as fresh.
    worker.display.last_sequence = None;
    let mut sinks = vec![FakeFrameSink::default()];

    worker.publish_frame_to(start + Duration::from_millis(1200), 1200, &mut sinks);

    assert!(sinks[0].messages.is_empty());
}

#[test]
fn occlusion_status_is_stale_and_preserves_the_clean_frame_age() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = clean_occlusion_worker(start);
    let acquired_at = worker
        .latest_admitted
        .read()
        .unwrap()
        .candidate
        .acquired_at_ms;
    occlude(&mut worker, start);

    worker.publish_status(start + Duration::from_millis(1600), 1600);

    let status = latest_capture_status(&worker.events);
    assert_eq!(status["phase"], "stale");
    assert_eq!(status["phase_reason"], "occluded");
    assert_eq!(status["frame_age_ms"], 1600 - acquired_at);
}

#[test]
fn occlusion_sends_stale_coverage_and_unknown_visibility_without_analysis() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = clean_occlusion_worker(start);
    let analyses = worker.analyzer.calls;

    occlude(&mut worker, start);

    assert_eq!(
        lock(&worker.risk.seen_coverage).last(),
        Some(&Coverage::Stale)
    );
    assert_eq!(lock(&worker.risk.seen_visible).last(), Some(&None));
    assert_eq!(worker.analyzer.calls, analyses);
}

fn assert_occlusion_recovery(next_result: Option<bool>) {
    let start = Instant::now();
    let mut worker = clean_occlusion_worker(start);
    let generation = worker.controller.as_ref().unwrap().generation().unwrap();
    occlude(&mut worker, start);
    worker.source.occlusion_result = next_result;

    worker.cycle_at(start + Duration::from_millis(1600), 1600);

    assert_ne!(worker.phase(1600), "live");
    assert!(worker.latest_admitted.read().is_none());
    fix2_assert_revalidated(&mut worker, start, 1700, generation);
}

#[test]
fn occlusion_false_restarts_calibration_with_a_new_generation() {
    let _gate = lock(&STATUS_TEST_GATE);
    assert_occlusion_recovery(Some(false));
}

#[test]
fn occlusion_unknown_after_true_stays_occluded_until_a_definite_false() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = clean_occlusion_worker(start);
    occlude(&mut worker, start);
    worker.source.occlusion_result = None;

    worker.cycle_at(start + Duration::from_millis(1600), 1600);

    assert_eq!(worker.occlusion, Some(true));
    assert_eq!(worker.phase_reason(1600), Some("occluded"));
    assert_eq!(worker.phase(1600), "stale");
}

#[test]
fn occlusion_unknown_does_not_block_normal_capture() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let worker = clean_occlusion_worker(start);
    assert_eq!(worker.source.occlusion_result, None);
    assert_eq!(worker.phase(986), "live");
    assert!(worker.latest_admitted.read().is_some());
}

#[test]
fn occlusion_checks_are_limited_to_two_per_second() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fake_worker(phase_source(), true, start, events());
    install_game_phase(&mut worker, Some(GamePhase::Pregame));
    for ms in [0, 100, 200, 499] {
        worker.cycle_at(start + Duration::from_millis(ms), ms);
    }
    assert_eq!(worker.source.occlusion_checks.get(), 1);
    for ms in [500, 600, 999] {
        worker.cycle_at(start + Duration::from_millis(ms), ms);
    }
    assert_eq!(worker.source.occlusion_checks.get(), 2);
    worker.cycle_at(start + Duration::from_millis(1000), 1000);
    assert_eq!(worker.source.occlusion_checks.get(), 3);
}

#[test]
fn occlusion_cache_is_used_until_the_next_half_second_check() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = clean_occlusion_worker(start);
    worker.source.occlusion_result = Some(false);
    worker.cycle_at(start + Duration::from_millis(1100), 1100);
    let checks = worker.source.occlusion_checks.get();
    worker.source.occlusion_result = Some(true);
    worker.cycle_at(start + Duration::from_millis(1200), 1200);
    assert_eq!(worker.source.occlusion_checks.get(), checks);
    assert_eq!(worker.phase(1200), "live");
    worker.cycle_at(start + Duration::from_millis(1600), 1600);
    assert_eq!(worker.source.occlusion_checks.get(), checks + 1);
    assert_eq!(worker.phase(1600), "stale");
}

#[test]
fn occlusion_reason_follows_geometry_and_user_controls_in_precedence() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = clean_occlusion_worker(start);
    occlude(&mut worker, start);
    assert_eq!(worker.phase_reason(1100), Some("occluded"));
    for reason in [
        "crop_out_of_bounds",
        "unsupported_resolution",
        "no_game_window",
    ] {
        worker.unsupported_reason = Some(reason);
        assert_eq!(worker.phase_reason(1100), Some(reason));
    }
    worker.game_phase = None;
    assert_eq!(worker.phase_reason(1100), Some("waiting_for_game"));
    worker.config.invalidate_user();
    assert_eq!(worker.phase_reason(1100), Some("user_invalidated"));
    worker.paused = true;
    assert_eq!(worker.phase_reason(1100), Some("paused"));
    worker.capture_enabled = false;
    assert_eq!(worker.phase_reason(1100), Some("capture_disabled"));
}

#[test]
fn occlusion_does_not_override_the_phase_gate_or_retain_frames_in_draft() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = clean_occlusion_worker(start);
    occlude(&mut worker, start);
    let checks = worker.source.occlusion_checks.get();
    worker.gsi = GsiView::new(|| GsiSnapshot {
        game_phase: Some(GamePhase::Draft),
        ..GsiSnapshot::default()
    });

    worker.cycle_at(start + Duration::from_millis(1200), 1200);

    assert_eq!(worker.phase(1200), "idle");
    assert_eq!(worker.phase_reason(1200), Some("waiting_for_game"));
    assert!(worker.latest_admitted.read().is_none());
    assert_eq!(worker.source.occlusion_checks.get(), checks);
}

#[test]
fn occlusion_timeout_status_is_null_before_one_second() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = calibrating_worker(start, 0, []);
    worker.capture_one(start, 0, None);
    worker.publish_status(start + Duration::from_millis(999), 999);
    let status = latest_capture_status(&worker.events);
    assert!(status.get("grab_timeouts_per_s").is_some());
    assert!(status["grab_timeouts_per_s"].is_null());
}

#[test]
fn occlusion_timeout_status_counts_timeouts_only_in_the_last_second() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = calibrating_worker(start, 0, []);
    worker.capture_one(start, 0, None);
    worker.capture_one(start + Duration::from_millis(400), 400, None);
    worker.source.queue_frame(1);
    worker.capture_one(start + Duration::from_millis(500), 500, None);
    worker.capture_one(start + Duration::from_millis(900), 900, None);
    worker.publish_status(start + Duration::from_millis(1500), 1500);
    assert_eq!(
        latest_capture_status(&worker.events)["grab_timeouts_per_s"],
        1
    );
    worker.publish_status(start + Duration::from_millis(2000), 2000);
    assert_eq!(
        latest_capture_status(&worker.events)["grab_timeouts_per_s"],
        0
    );
}

#[test]
fn occlusion_timeout_status_is_zero_after_one_second_without_a_timeout() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fake_worker(phase_source(), true, start, events());
    worker.publish_status(start + Duration::from_secs(1), 1000);
    assert_eq!(
        latest_capture_status(&worker.events)["grab_timeouts_per_s"],
        0
    );
}

#[test]
fn occlusion_timeout_counter_includes_proposal_wait_timeouts() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = worker_with_profile(start, phase_source().profile.unwrap().0);
    worker.proposal_search_rect = worker.profile_rect;
    worker.source.grabs.push_back((Grab::Timeout, Vec::new()));
    worker.capture_proposal_frame(start + Duration::from_millis(100), 100);
    worker.publish_status(start + Duration::from_millis(1000), 1000);
    assert_eq!(
        latest_capture_status(&worker.events)["grab_timeouts_per_s"],
        1
    );
}

#[test]
fn occlusion_cache_is_not_reused_for_a_different_crop() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = clean_occlusion_worker(start);
    occlude(&mut worker, start);
    let checks = worker.source.occlusion_checks.get();
    worker
        .config
        .set(CaptureConfigPatch {
            crop: Some(CropOffsets {
                dx: 1,
                ..CropOffsets::default()
            }),
            ..CaptureConfigPatch::default()
        })
        .unwrap();

    worker.cycle_at(start + Duration::from_millis(1200), 1200);

    assert_eq!(worker.source.occlusion_checks.get(), checks);
    assert_eq!(worker.phase(1200), "calibrating");
    assert_ne!(worker.phase_reason(1200), Some("occluded"));
}

fn admitted_pixels(sequence: u64, at_ms: u64) -> AdmittedPixels {
    let candidate = CandidateFrame {
        command_generation: 0,
        output_id: 4,
        session_epoch: 7,
        sequence,
        acquired_at_ms: at_ms,
        width: 1,
        height: 1,
        stride: 4,
        bgra: Arc::from([1_u8, 2, 3, 255]),
        structural_ok: true,
    };
    AdmittedPixels {
        candidate,
        header: FrameHeader {
            source: CaptureSource::Dxgi,
            session_epoch: 7,
            calibration_generation: 1,
            output_id: 4,
            sequence,
            acquired_at_ms: at_ms,
        },
    }
}

#[test]
fn unknown_snapshot_gives_unknown_fields() {
    let s = GsiSnapshot::from_snapshot(&json!({"own": null, "source": {"age_ms": null}}));
    assert_eq!(s, GsiSnapshot::default());
}

#[test]
fn snapshot_fields_are_read_and_hp_percent_is_derived() {
    let s = GsiSnapshot::from_snapshot(&json!({
        "own": {"team": "dire", "fields": {
            "hp": {"value": 150, "availability": "fresh"},
            "max_hp": {"value": 600, "availability": "fresh"},
            "alive": {"value": true, "availability": "fresh"}}},
        "source": {"age_ms": 120},
        "session_epoch": 8
    }));
    assert_eq!(s.team.as_deref(), Some("dire"));
    assert_eq!(s.session_epoch, Some(8));
    assert_eq!(s.hp_pct, Some(25));
    assert_eq!(s.alive, Some(true));
    assert!(!s.in_match);
    assert_eq!(s.age_ms, Some(120));
    assert!(s.recent_events.is_empty());
}

#[test]
fn zero_max_hp_is_unknown_not_zero_percent() {
    let s = GsiSnapshot::from_snapshot(&json!({
        "own": {"fields": {"hp": {"value": 0}, "max_hp": {"value": 0}}}, "source": {}
    }));
    assert_eq!(s.hp_pct, None);
}

#[test]
fn capture_status_is_unknown_until_the_worker_publishes_a_sample() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    *lock(capture_status_slot()) = None;
    let status = super::capture_status();

    assert_eq!(status["phase"], "unknown");
    assert!(status["fps_measured"].is_null());
    assert!(status["frame_age_ms"].is_null());
}

#[test]
fn capture_phase_labels_match_the_renderer_contract() {
    let allowed = [
        "idle",
        "unsupported",
        "calibrating",
        "live",
        "stale",
        "coverage_unavailable",
        "lost",
        "unknown",
    ];
    let labels = [
        CapturePhase::Unsupported,
        CapturePhase::Calibrating,
        CapturePhase::RecalibrationNeeded,
        CapturePhase::Live,
        CapturePhase::Lite,
        CapturePhase::Stale,
        CapturePhase::CoverageUnavailable,
        CapturePhase::Lost,
    ]
    .map(|phase| capture_phase_label(Some(phase)));

    assert!(labels.iter().all(|label| allowed.contains(label)));
    assert!(allowed.contains(&"unknown"));
    assert_eq!(capture_phase_label(None), "idle");
}

#[test]
fn capture_stays_idle_during_draft_then_grabs_in_pregame() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut source = phase_source();
    source.queue_sized_frame(64, 64, 1);
    let mut worker = fake_worker(source, true, start, events());
    let phase = install_game_phase(&mut worker, Some(GamePhase::Draft));

    worker.cycle_at(start, 0);
    assert!(worker.source.grabbed_rects.is_empty());
    assert_eq!(worker.source.open_calls, 0);

    *lock(&phase) = Some(GamePhase::Pregame);
    worker.cycle_at(start + Duration::from_millis(100), 100);

    assert_eq!(worker.source.grabbed_rects.len(), 1);
    assert_eq!(worker.analyzer.structural_calls, 1);
}

#[test]
fn approved_draft_crop_reaches_only_the_control_packet() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
    let rect = geometry.strip_rect;
    let mut source = phase_source();
    source.occlusion_result = Some(false);
    let mut pixels = crate::draft_bar::tests::synthetic_strip(&geometry);
    let marker = b"SYNTHETIC_PRIVATE_LABEL";
    let label_start = 80 * rect.width as usize * 4;
    pixels[label_start..label_start + marker.len()].copy_from_slice(marker);
    source.grabs.push_back((
        Grab::Frame {
            width: rect.width,
            height: rect.height,
            stride: rect.width * 4,
            acquired_us: 0,
        },
        pixels,
    ));
    let events = events();
    let published = events.0.clone();
    let mut worker = fake_worker(source, true, start, events);
    worker.draft_references = crate::draft_bar::tests::synthetic_matcher;
    let feed = Arc::new(Mutex::new(GsiSnapshot {
        game_phase: Some(GamePhase::Draft),
        draft_bar_allowed: true,
        draft_screen: Some("strategy_time"),
        session_epoch: Some(7),
        draft_age_ms: Some(0),
        ..GsiSnapshot::default()
    }));
    let input = feed.clone();
    worker.gsi = GsiView::new(move || lock(&input).clone());
    let logs = crate::logging::collect_test_logs(|| {
        worker.cycle_at(start, 0);
        worker.cycle_at(start + Duration::from_secs(1), 1000);
    });
    assert_eq!(worker.source.grabbed_rects, [rect]);
    assert_eq!(worker.analyzer.structural_calls, 0);
    let mut minimap_sinks = vec![FakeFrameSink {
        messages: Vec::new(),
        fail: false,
    }];
    worker.publish_frame_to(start + Duration::from_secs(1), 1000, &mut minimap_sinks);
    assert!(minimap_sinks[0].messages.is_empty());
    let packet = lock(&worker.draft)
        .packet(Some(7), Instant::now(), true)
        .unwrap();
    let hero = b"npc_dota_hero_synthetic_one";
    assert!(packet.windows(hero.len()).any(|part| part == hero));
    assert!(packet.windows(marker.len()).any(|part| part == marker));
    assert!(draft_bar_window_allowed("control"));
    for label in ["main", "overlay", "hud", ""] {
        assert!(!draft_bar_window_allowed(label));
    }
    let events: Vec<&str> = logs.iter().map(|entry| entry.event.as_str()).collect();
    assert!(events.contains(&"draft_capture_started"), "{events:?}");
    let identified = logs
        .iter()
        .find(|entry| entry.event == "draft_bar_identified")
        .expect("5b count is logged");
    assert!(identified.fields["identified"].as_u64().unwrap() >= 1);
    assert_eq!(identified.fields["slots"], 10);
    let scores = logs
        .iter()
        .find(|entry| entry.event == "draft_bar_scores")
        .expect("per-slot best scores are logged");
    let values: Vec<u64> = scores.fields["scores"]
        .as_str()
        .unwrap()
        .split(' ')
        .map(|value| value.parse().unwrap())
        .collect();
    assert_eq!(values.len(), 10);
    assert!(values.iter().all(|value| *value <= 100));
    assert_eq!(
        scores.fields["reasons"]
            .as_str()
            .unwrap()
            .split(' ')
            .count(),
        10
    );
    let margins: Vec<u64> = scores.fields["margins"]
        .as_str()
        .unwrap()
        .split(' ')
        .map(|value| value.parse().unwrap())
        .collect();
    assert_eq!(margins.len(), 10, "top-1 margin per slot, numbers only");
    assert!(margins.iter().all(|value| *value <= 100));
    assert_eq!(scores.fields["margin_threshold"], 8);
    assert!(!scores.fields.to_string().contains("synthetic_one"));
    let roster = logs
        .iter()
        .find(|entry| entry.event == "draft_roster_changed")
        .expect("roster counts are logged");
    assert!(roster.fields["heroes"].as_u64().unwrap() >= 1);
    assert!(roster.fields["colours"].is_u64() && roster.fields["lanes"].is_u64());
    assert!(!roster.fields.to_string().contains("synthetic_one"));
    assert_eq!(scores.fields["threshold"], 82);
    // Owner 2026-12-11: `draft_slot_hero_changed` logs hero ids (game facts) of slot
    // changes; no other line carries a hero id, and no line carries player data.
    let change = logs
        .iter()
        .find(|entry| entry.event == "draft_slot_hero_changed")
        .expect("the first identification of a slot is logged");
    assert_eq!(change.fields["old_hero_id"], "none");
    assert_eq!(change.fields["draft_screen"], "strategy_time");
    assert!(change.fields["score_x100"].as_i64().unwrap() >= 82);
    assert_eq!(change.fields["emitted"], 1);
    for entry in logs {
        let serialized = serde_json::to_string(&entry).unwrap();
        assert!(!serialized.contains("PRIVATE_LABEL"));
        if entry.event != "draft_slot_hero_changed" {
            assert!(!serialized.contains("synthetic_one"), "{serialized}");
        }
    }
    let emitted = lock(&published);
    assert!(emitted
        .iter()
        .any(|(name, body)| name == "resource://sample"
            && body["draft_bar_cycle_ms_mean"].is_number()));
    for (name, body) in emitted.iter() {
        assert!(!name.contains("draft"));
        let serialized = body.to_string();
        assert!(!serialized.contains("synthetic_one") && !serialized.contains("PRIVATE_LABEL"));
        assert!(!serialized.contains("hero_id") && !serialized.contains("pixels"));
    }
    drop(emitted);
    assert!(!worker.config.data_dir.join(CAPTURE_CONFIG_FILE).exists());

    lock(&feed).game_phase = Some(GamePhase::PostGame);
    worker.cycle_at(start + Duration::from_secs(2), 2000);
    assert_eq!(worker.source.grabbed_rects, [rect]);
    let ended = lock(&worker.draft)
        .packet(None, Instant::now(), true)
        .unwrap();
    assert!(!ended.windows(hero.len()).any(|part| part == hero));
    assert!(!ended.windows(marker.len()).any(|part| part == marker));
}

#[test]
fn draft_gate_requires_fresh_gsi_and_a_session_epoch() {
    let mut snapshot = GsiSnapshot {
        game_phase: Some(GamePhase::Draft),
        draft_bar_allowed: true,
        session_epoch: Some(7),
        draft_age_ms: Some(0),
        ..GsiSnapshot::default()
    };
    assert_eq!(draft_epoch(&snapshot), Some(7));
    assert!(!game_phase_allows_capture(snapshot.game_phase));
    // The own snapshot has no age during the draft; only the intake draft age counts.
    snapshot.age_ms = None;
    assert_eq!(draft_epoch(&snapshot), Some(7));
    snapshot.draft_age_ms = Some(kohbor_gsi::FRESH_MAX_AGE_MS + 1);
    assert_eq!(draft_gate(&snapshot), Err("gsi_not_fresh"));
    snapshot.draft_age_ms = None;
    assert_eq!(draft_gate(&snapshot), Err("gsi_not_fresh"));
    snapshot.draft_age_ms = Some(0);
    snapshot.session_epoch = None;
    assert_eq!(draft_gate(&snapshot), Err("no_session_epoch"));
    snapshot.session_epoch = Some(7);
    snapshot.draft_bar_allowed = false;
    assert_eq!(draft_gate(&snapshot), Err("draft_bar_not_allowed"));
    snapshot.game_phase = Some(GamePhase::Pregame);
    assert_eq!(draft_gate(&snapshot), Err("not_draft_phase"));
}

/// Owner 2026-12-11: during TEAM_SHOWCASE (`draft_bar_allowed` but no exact draft screen)
/// the strip is still grabbed for the control-window display, but no frame is scored and the
/// roster stays as it was. Evidence class: synthetic.
#[test]
fn team_showcase_frames_are_grabbed_for_display_but_never_identified() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let geometry = draft_bar_geometry(1920, 1080, 100).unwrap();
    let rect = geometry.strip_rect;
    let mut source = phase_source();
    source.occlusion_result = Some(false);
    source.grabs.push_back((
        Grab::Frame {
            width: rect.width,
            height: rect.height,
            stride: rect.width * 4,
            acquired_us: 0,
        },
        crate::draft_bar::tests::synthetic_strip(&geometry),
    ));
    let mut worker = fake_worker(source, true, start, events());
    worker.draft_references = crate::draft_bar::tests::synthetic_matcher;
    worker.gsi = GsiView::new(|| GsiSnapshot {
        game_phase: Some(GamePhase::Draft),
        draft_bar_allowed: true,
        draft_screen: None,
        session_epoch: Some(7),
        draft_age_ms: Some(0),
        ..GsiSnapshot::default()
    });
    let logs = crate::logging::collect_test_logs(|| {
        worker.cycle_at(start, 0);
        worker.cycle_at(start + Duration::from_secs(1), 1000);
    });
    assert_eq!(worker.source.grabbed_rects, [rect]);
    assert_eq!(worker.grab_total, 1);
    let memory = lock(&worker.draft);
    assert_eq!(memory.roster().counts().heroes, 0);
    let (has_frame, _, identified) = memory.log_summary();
    assert!(
        has_frame,
        "the showcase frame is kept for the strip display"
    );
    assert_eq!(identified, 0);
    drop(memory);
    let events: Vec<&str> = logs.iter().map(|entry| entry.event.as_str()).collect();
    assert!(!events.contains(&"draft_slot_hero_changed"), "{events:?}");
    let gate = logs
        .iter()
        .find(|entry| entry.event == "draft_identify_gate")
        .expect("the identification gate is logged");
    assert_eq!(gate.fields["identify"], false);
    assert_eq!(gate.fields["draft_screen"], "none");
}

/// Evidence class: synthetic. The slot-change log stops at 60 lines per session epoch and
/// starts again for a new epoch.
#[test]
fn slot_change_log_is_capped_per_session() {
    let mut log = SlotChangeLog::default();
    for _ in 0..SLOT_CHANGE_LOG_MAX {
        assert!(log.admit(3));
    }
    assert!(!log.admit(3));
    assert_eq!(log.emitted, 60);
    assert!(log.admit(4));
    assert_eq!(log.emitted, 1);
}

/// Evidence class: synthetic. The duplicate-hero line is written once per change of the slot
/// mask, not on every cycle, and once more when the duplicate is gone.
#[test]
fn roster_duplicate_line_is_logged_once_per_change() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fake_worker(phase_source(), true, start, events());
    {
        let mut memory = lock(&worker.draft);
        memory.observe(Some(7), false, false);
    }
    let draft = worker.draft.clone();
    let set = |slot: usize, hero: &str| {
        lock(&draft).roster_mut().slots[slot].hero.value = Some(hero.to_owned());
    };
    let logs = crate::logging::collect_test_logs(|| {
        worker.log_roster_duplicates(None);
        set(2, "npc_dota_hero_queenofpain");
        set(6, "npc_dota_hero_queenofpain");
        worker.log_roster_duplicates(None);
        worker.log_roster_duplicates(None);
        set(6, "npc_dota_hero_omniknight");
        worker.log_roster_duplicates(None);
        worker.log_roster_duplicates(None);
    });
    let lines: Vec<_> = logs
        .iter()
        .filter(|entry| entry.event == "draft_roster_duplicate_heroes")
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0].fields["slots_mask"], (1 << 2) | (1 << 6));
    assert_eq!(lines[0].fields["slots"], 2);
    assert_eq!(lines[0].fields["hero_ids"], "npc_dota_hero_queenofpain");
    assert_eq!(lines[1].fields["slots_mask"], 0);
}

/// Owner 2026-12-11: a hero held in one enemy slot and one ally slot is unknown in the
/// enemy roster; the other enemies stay known. Evidence class: synthetic.
#[test]
fn enemy_roster_hides_a_hero_also_held_in_an_ally_slot() {
    // The 2026-12-10 case: own side Dire, Queen of Pain held in Radiant 2 and Dire 6.
    let roster = roster_with(&[
        (0, "npc_dota_hero_rubick"),
        (1, "npc_dota_hero_skeleton_king"),
        (2, "npc_dota_hero_queenofpain"),
        (3, "npc_dota_hero_shadow_shaman"),
        (4, "npc_dota_hero_bex"),
        (6, "npc_dota_hero_queenofpain"),
        (9, "npc_dota_hero_sniper"),
    ]);
    let slots = enemy_roster_slots(partial_roster_gate("dire"), &roster.slots).unwrap();
    assert_eq!(slots[2], None);
    assert_eq!(slots[0].as_deref(), Some("npc_dota_hero_rubick"));
    assert_eq!(slots[4].as_deref(), Some("npc_dota_hero_bex"));
    // The memory still holds both copies.
    assert_eq!(
        roster.slots[2].hero.value.as_deref(),
        Some("npc_dota_hero_queenofpain")
    );
    // A duplicate within the enemy team is unknown in both slots, the rest stays known.
    let roster = roster_with(&[
        (5, "npc_dota_hero_axe"),
        (6, "npc_dota_hero_bane"),
        (8, "npc_dota_hero_axe"),
    ]);
    let slots = enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots).unwrap();
    assert_eq!(
        slots,
        vec![
            None,
            Some("npc_dota_hero_bane".to_owned()),
            None,
            None,
            None
        ]
    );
    // The roster-state line counts duplicated slots as unknown.
    let state = RosterState::new(&roster.slots, &[]);
    assert_eq!(state.dire_known, 1);
    assert_eq!(
        state.unknown_mask & ((1 << 5) | (1 << 8)),
        (1 << 5) | (1 << 8)
    );
}

#[test]
fn draft_capture_drops_pixels_when_the_match_ends_during_the_grab() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut source = phase_source();
    let rect = draft_bar_geometry(1920, 1080, 100).unwrap().strip_rect;
    source.occlusion_result = Some(false);
    source.queue_sized_frame(rect.width, rect.height, 1);
    let phase = Arc::new(Mutex::new(GamePhase::Draft));
    let change = phase.clone();
    source.after_grab = Some(Arc::new(move || *lock(&change) = GamePhase::PostGame));
    let mut worker = fake_worker(source, true, start, events());
    worker.gsi = GsiView::new(move || GsiSnapshot {
        game_phase: Some(*lock(&phase)),
        draft_bar_allowed: true,
        session_epoch: Some(7),
        draft_age_ms: Some(0),
        ..GsiSnapshot::default()
    });
    worker.cycle_at(start, 0);
    worker.cycle_at(start + Duration::from_millis(100), 100);
    assert_eq!(worker.source.grabbed_rects, [rect]);
    assert_eq!(worker.grab_total, 0);
    let packet = lock(&worker.draft)
        .packet(Some(7), Instant::now(), true)
        .unwrap();
    let len = u32::from_le_bytes(packet[..4].try_into().unwrap()) as usize;
    assert_eq!(packet.len(), 4 + len);
}

#[test]
fn live_to_postgame_stops_grabs() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut source = phase_source();
    source.queue_sized_frame(64, 64, 1);
    source.queue_sized_frame(64, 64, 2);
    let mut worker = fake_worker(source, true, start, events());
    let phase = install_game_phase(&mut worker, Some(GamePhase::Live));

    worker.cycle_at(start, 0);
    assert_eq!(worker.source.grabbed_rects.len(), 1);

    *lock(&phase) = Some(GamePhase::PostGame);
    worker.cycle_at(start + Duration::from_millis(100), 100);

    assert_eq!(worker.source.grabbed_rects.len(), 1);
}

#[test]
fn unknown_game_phase_never_grabs_or_runs_vision_analysis() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut source = phase_source();
    source.queue_sized_frame(64, 64, 1);
    let mut worker = fake_worker(source, true, start, events());
    install_game_phase(&mut worker, None);

    worker.cycle_at(start, 0);

    assert!(worker.source.grabbed_rects.is_empty());
    assert_eq!(worker.analyzer.structural_calls, 0);
    assert_eq!(worker.analyzer.calls, 0);
    assert_eq!(
        lock(&worker.risk.seen_coverage).as_slice(),
        &[Coverage::Unavailable]
    );
    assert_eq!(lock(&worker.risk.seen_visible).as_slice(), &[None]);
}

#[test]
fn idle_phase_clears_admitted_frames_before_publication() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fake_worker(phase_source(), true, start, events());
    let mut controller = FakeCaptureAccess::unvalidated(7);
    controller.validated = true;
    controller.last_healthy_ms = Some(0);
    worker.controller = Some(controller);
    worker.latest_admitted.replace(admitted_pixels(1, 0));
    worker.consecutive_passes = 29;
    install_game_phase(&mut worker, None);

    worker.cycle_at(start + Duration::from_millis(100), 100);
    let mut sinks = vec![FakeFrameSink::default()];
    worker.publish_frame_to(start + Duration::from_millis(100), 100, &mut sinks);

    assert!(worker.latest_admitted.read().is_none());
    assert_eq!(worker.consecutive_passes, 0);
    assert!(sinks[0].messages.is_empty());
}

#[test]
fn idle_status_reports_waiting_for_game() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let sink = events();
    let mut worker = fake_worker(phase_source(), true, start, sink.clone());
    install_game_phase(&mut worker, Some(GamePhase::Draft));

    worker.cycle_at(start, 0);

    let status = latest_capture_status(&sink);
    assert_eq!(status["phase"], "idle");
    assert_eq!(status["phase_reason"], "waiting_for_game");
}

#[test]
fn phase_reason_precedence_is_explicit_and_stable() {
    let cases = [
        (
            false,
            true,
            true,
            true,
            None,
            true,
            Some("access_lost"),
            true,
            Some("capture_disabled"),
        ),
        (
            true,
            true,
            true,
            true,
            None,
            true,
            Some("access_lost"),
            true,
            Some("paused"),
        ),
        (
            true,
            false,
            true,
            true,
            Some("no_game_window"),
            false,
            None,
            true,
            Some("user_invalidated"),
        ),
        (
            true,
            false,
            false,
            true,
            Some("no_game_window"),
            false,
            None,
            true,
            Some("waiting_for_game"),
        ),
        (
            true,
            false,
            false,
            false,
            Some("no_game_window"),
            false,
            None,
            true,
            Some("no_game_window"),
        ),
        (
            true,
            false,
            false,
            false,
            Some("crop_out_of_bounds"),
            false,
            None,
            true,
            Some("crop_out_of_bounds"),
        ),
        (
            true,
            false,
            false,
            false,
            Some("unsupported_resolution"),
            false,
            None,
            true,
            Some("unsupported_resolution"),
        ),
        (
            true,
            false,
            false,
            false,
            None,
            false,
            None,
            true,
            Some("calibrating"),
        ),
        (
            true,
            false,
            false,
            false,
            None,
            true,
            Some("access_lost"),
            false,
            Some("access_lost"),
        ),
        (true, false, false, false, None, false, None, false, None),
    ];

    for (
        enabled,
        paused,
        invalidated,
        waiting,
        unsupported,
        lost,
        previous,
        calibrating,
        expected,
    ) in cases
    {
        assert_eq!(
            resolve_phase_reason(PhaseReasonInputs {
                capture_enabled: enabled,
                paused,
                user_invalidated: invalidated,
                waiting_for_game: waiting,
                no_game_window: unsupported == Some("no_game_window"),
                unsupported_reason: unsupported,
                occluded: false,
                lost,
                previous_reason: previous,
                calibrating,
            }),
            expected
        );
    }
    for geometry_reason in ["crop_out_of_bounds", "unsupported_resolution"] {
        assert_eq!(
            resolve_phase_reason(PhaseReasonInputs {
                capture_enabled: true,
                paused: false,
                user_invalidated: false,
                waiting_for_game: false,
                no_game_window: true,
                unsupported_reason: Some(geometry_reason),
                occluded: false,
                lost: false,
                previous_reason: None,
                calibrating: true,
            }),
            Some("no_game_window")
        );
    }
}

#[test]
fn phase_flap_restarts_calibration_before_frames_can_go_live() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut source = phase_source();
    for sequence in 1..=32 {
        source.queue_sized_frame(64, 64, sequence);
    }
    let mut worker = fake_worker(source, true, start, events());
    let phase = install_game_phase(&mut worker, Some(GamePhase::Pregame));

    for index in 0..30_u64 {
        let at = start + Duration::from_millis(index * 100);
        worker.cycle_at(at, index * 100);
    }
    assert!(worker.controller.as_ref().unwrap().crop_visible());
    let first_generation = worker.controller.as_ref().unwrap().generation;

    *lock(&phase) = Some(GamePhase::Draft);
    worker.cycle_at(start + Duration::from_secs(3), 3000);
    assert!(worker.latest_admitted.read().is_none());

    *lock(&phase) = Some(GamePhase::Pregame);
    worker.cycle_at(start + Duration::from_millis(3100), 3100);

    let controller = worker.controller.as_ref().unwrap();
    assert!(controller.generation > first_generation);
    assert!(!controller.crop_visible());
    assert!(worker.latest_admitted.read().is_none());
    assert_eq!(worker.phase(3100), "calibrating");
}

#[test]
fn capture_disabled_reason_beats_waiting_for_game() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let sink = events();
    let mut worker = fake_worker(phase_source(), false, start, sink.clone());
    install_game_phase(&mut worker, None);

    worker.cycle_at(start, 0);

    let status = latest_capture_status(&sink);
    assert_eq!(status["phase"], "unsupported");
    assert_eq!(status["phase_reason"], "capture_disabled");
    assert!(worker.source.grabbed_rects.is_empty());
}

#[test]
fn paused_reason_beats_waiting_for_game() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let sink = events();
    let mut worker = fake_worker(phase_source(), true, start, sink.clone());
    worker
        .config
        .set(CaptureConfigPatch {
            paused: Some(true),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    install_game_phase(&mut worker, None);

    worker.cycle_at(start, 0);

    let status = latest_capture_status(&sink);
    assert_eq!(status["phase"], "paused");
    assert_eq!(status["phase_reason"], "paused");
    assert!(worker.source.grabbed_rects.is_empty());
}

#[test]
fn user_invalidation_reason_beats_waiting_for_game() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let sink = events();
    let mut worker = fake_worker(phase_source(), true, start, sink.clone());
    worker.config.invalidate_user();
    install_game_phase(&mut worker, None);

    worker.cycle_at(start, 0);

    let status = latest_capture_status(&sink);
    assert_eq!(status["phase"], "unsupported");
    assert_eq!(status["phase_reason"], "user_invalidated");
    assert!(worker.source.grabbed_rects.is_empty());
}

#[test]
fn active_phase_preserves_no_game_window_reason() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let sink = events();
    let mut source = phase_source();
    source.window = None;
    let mut worker = fake_worker(source, true, start, sink.clone());
    install_game_phase(&mut worker, Some(GamePhase::Pregame));

    worker.cycle_at(start, 0);

    let status = latest_capture_status(&sink);
    assert_eq!(status["phase"], "unsupported");
    assert_eq!(status["phase_reason"], "no_game_window");
    assert!(worker.source.grabbed_rects.is_empty());
}

#[test]
fn missing_window_reason_precedes_geometry_errors() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    for resolution_error in [false, true] {
        let start = Instant::now();
        let mut source = phase_source();
        source.window = None;
        if resolution_error {
            source.profile = None;
        } else {
            source.profile.as_mut().unwrap().0.width = 1;
        }
        let mut worker = fake_worker(source, true, start, events());
        install_game_phase(&mut worker, Some(GamePhase::Pregame));

        worker.cycle_at(start, 0);

        assert_eq!(worker.phase_reason(0), Some("no_game_window"));
        assert!(worker.source.grabbed_rects.is_empty());
    }
}

#[test]
fn idle_risk_and_resource_ticks_continue_with_unavailable_vision() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let sink = events();
    let mut worker = fake_worker(phase_source(), true, start, sink.clone());
    install_game_phase(&mut worker, None);

    worker.cycle_at(start, 0);
    worker.cycle_at(start + Duration::from_millis(100), 100);

    assert_eq!(
        lock(&worker.risk.seen_coverage).as_slice(),
        &[Coverage::Unavailable; 2]
    );
    assert_eq!(lock(&worker.risk.seen_visible).as_slice(), &[None, None]);
    assert!(lock(&sink.0)
        .iter()
        .any(|(event, _)| event == "resource://sample"));
    assert!(worker.source.grabbed_rects.is_empty());
}

#[test]
fn game_phase_mapping_is_one_to_one_and_snapshots_start_unknown() {
    let phases = [
        (kohbor_gsi::Phase::Draft, GamePhase::Draft),
        (kohbor_gsi::Phase::Pregame, GamePhase::Pregame),
        (kohbor_gsi::Phase::Live, GamePhase::Live),
        (kohbor_gsi::Phase::PostGame, GamePhase::PostGame),
    ];
    for (intake, capture) in phases {
        assert_eq!(GamePhase::from(intake), capture);
    }
    assert_eq!(GsiSnapshot::default().game_phase, None);
    assert_eq!(GsiSnapshot::from_snapshot(&json!({})).game_phase, None);
}

#[test]
fn occluded_cache_has_stale_status_and_waits_for_an_eligible_phase() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let sink = events();
    let mut worker = fake_worker(phase_source(), true, start, sink.clone());
    assert_ne!(worker.phase_reason(0), Some(PHASE_REASON_OCCLUDED));

    worker.occlusion = Some(true);
    worker.publish_status(start, 0);
    let status = latest_capture_status(&sink);
    assert_eq!(status["phase"], "stale");
    assert_eq!(status["phase_reason"], "occluded");

    worker.game_phase = Some(GamePhase::Draft);
    worker.publish_status(start, 0);
    assert_eq!(
        latest_capture_status(&sink)["phase_reason"],
        "waiting_for_game"
    );
    assert!(worker.source.grabbed_rects.is_empty());
}

#[test]
fn idle_phase_blocks_proposal_grabs() {
    let start = Instant::now();
    let mut worker = fake_worker(phase_source(), true, start, events());
    worker.game_phase = None;
    worker.proposal_search_rect = worker.source.profile.as_ref().map(|(rect, _)| *rect);
    worker.output = worker.source.output;

    worker.capture_proposal_frame(start, 0);

    assert!(worker.source.grabbed_rects.is_empty());
    assert_eq!(worker.proposal_frames_seen, 0);
}

#[test]
fn idle_phase_rejects_candidate_admission() {
    let start = Instant::now();
    let mut worker = fake_worker(phase_source(), true, start, events());
    let mut controller = FakeCaptureAccess::unvalidated(7);
    controller.validated = true;
    controller.generation = 1;
    worker.controller = Some(controller);
    worker.game_phase = None;

    assert!(!worker.admit_candidate(admitted_pixels(1, 0).candidate, 0));
    assert!(worker.latest_admitted.read().is_none());
}

#[test]
fn frame_message_preserves_the_32_byte_header_and_appends_bgra_rows() {
    let header = [0xA5; FRAME_HEADER_LEN];
    let bgra = [1, 2, 3, 4, 5, 6, 7, 8];
    let message = frame_message(&header, &bgra);

    assert_eq!(message.len(), FRAME_HEADER_LEN + bgra.len());
    assert_eq!(&message[..FRAME_HEADER_LEN], &header);
    assert_eq!(&message[FRAME_HEADER_LEN..], &bgra);
}

#[test]
fn production_header_matches_the_authoritative_little_endian_layout() {
    let mut frame = admitted_pixels(0x99AA_BBCC, 0);
    frame.candidate.width = 2;
    frame.candidate.height = 3;
    frame.candidate.stride = 8;
    frame.candidate.session_epoch = 0x1122_3344;
    frame.candidate.bgra = Arc::from(vec![0xAB; 24]);
    frame.header.session_epoch = 0x1122_3344;
    frame.header.calibration_generation = 0x5566_7788;
    let header = MvpFrameHeaderCodec
        .encode_header(&frame, 0xDDEE_FF00)
        .unwrap();
    let expected = [
        0x50, 0x41, 0x4D, 0x4B, // magic u32
        0x01, 0x00, // version u16
        0x00, 0x00, // flags u16
        0x02, 0x00, // width u16
        0x03, 0x00, // height u16
        0x08, 0x00, 0x00, 0x00, // stride u32
        0x44, 0x33, 0x22, 0x11, // session_epoch u32
        0x88, 0x77, 0x66, 0x55, // calibration_generation u32
        0xCC, 0xBB, 0xAA, 0x99, // frame_seq u32
        0x00, 0xFF, 0xEE, 0xDD, // age_ms u32
    ];
    assert_eq!(header, expected);
    let message = frame_message(&header, &frame.candidate.bgra);
    assert_eq!(message.len(), FRAME_HEADER_LEN + 24);
    let start = Instant::now();
    let mut limiter = DisplayLimiter::new(start);
    let mut sinks = vec![FakeFrameSink::default()];
    assert!(send_frame(
        &frame,
        true,
        start,
        0xDDEE_FF00,
        &MvpFrameHeaderCodec,
        &mut limiter,
        &mut sinks,
    ));
    assert_eq!(&sinks[0].messages[0][..FRAME_HEADER_LEN], &expected);
    assert_eq!(sinks[0].messages[0].len(), FRAME_HEADER_LEN + 24);
    assert_eq!(&sinks[0].messages[0][FRAME_HEADER_LEN..], &[0xAB; 24]);
}

#[test]
fn display_limiter_never_sends_above_30_fps() {
    let start = Instant::now();
    let mut limiter = DisplayLimiter::new(start);
    let codec = MvpFrameHeaderCodec;
    let mut sinks = vec![FakeFrameSink::default()];
    for millisecond in 0..1000_u64 {
        let now = start + Duration::from_millis(millisecond);
        let frame = admitted_pixels(millisecond + 1, millisecond);
        send_frame(
            &frame,
            true,
            now,
            millisecond,
            &codec,
            &mut limiter,
            &mut sinks,
        );
    }

    assert_eq!(sinks[0].messages.len(), 30);
    assert_eq!(
        limiter.sent_rate.rate(start + Duration::from_secs(1)),
        Some(30)
    );
}

#[test]
fn frame_sender_withholds_frames_until_crop_is_validated_and_after_invalidation() {
    let start = Instant::now();
    let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
    worker.controller = Some(FakeCaptureAccess::unvalidated(7));
    worker.latest_admitted.replace(admitted_pixels(1, 0));
    let mut sinks = vec![FakeFrameSink::default()];

    worker.publish_frame_to(start, 0, &mut sinks);
    assert!(sinks[0].messages.is_empty());

    let controller = worker.controller.as_mut().unwrap();
    controller.validated = true;
    controller.last_healthy_ms = Some(0);
    worker.publish_frame_to(start + DISPLAY_INTERVAL, 33, &mut sinks);
    assert_eq!(sinks[0].messages.len(), 1);

    worker.config.invalidate_user();
    worker.invalidate_for_user(33);
    worker.publish_frame_to(start + DISPLAY_INTERVAL + DISPLAY_INTERVAL, 66, &mut sinks);
    assert_eq!(sinks[0].messages.len(), 1);
}

#[test]
fn user_invalidation_clears_admitted_pixels_and_stays_unsupported() {
    let start = Instant::now();
    let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
    let mut controller = FakeCaptureAccess::unvalidated(7);
    controller.validated = true;
    controller.last_healthy_ms = Some(0);
    worker.controller = Some(controller);
    worker.latest_admitted.replace(admitted_pixels(1, 0));

    worker.config.invalidate_user();
    worker.invalidate_for_user(10);

    assert!(worker.user_invalidated);
    assert_eq!(worker.phase(10), "unsupported");
    assert!(worker.latest_admitted.read().is_none());
    assert!(!worker.controller.as_ref().unwrap().crop_visible());
}

#[test]
fn user_invalidation_prevents_later_frame_publication() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
    let mut controller = FakeCaptureAccess::unvalidated(7);
    controller.validated = true;
    controller.last_healthy_ms = Some(0);
    worker.controller = Some(controller);
    worker.latest_admitted.replace(admitted_pixels(1, 0));
    worker.config.invalidate_user();
    worker.cycle_at(start, 10);
    let mut sinks = vec![FakeFrameSink::default()];

    worker.publish_frame_to(start, 10, &mut sinks);

    assert!(sinks[0].messages.is_empty());
    assert!(worker.user_invalidated);
    assert_eq!(worker.phase(10), "unsupported");
    assert!(worker.latest_admitted.read().is_none());
}

#[test]
fn timeout_refreshes_health_then_stale_and_unavailable_boundaries_apply() {
    let mut controller = FakeCaptureAccess::unvalidated(7);
    controller.validated = true;
    controller.last_healthy_ms = Some(100);
    controller.record_cycle(2100, CycleOutcome::HealthyTimeout);

    assert_eq!(controller.phase(4100), CapturePhase::Live);
    assert_eq!(controller.phase(4101), CapturePhase::Stale);
    assert_eq!(controller.phase(7101), CapturePhase::CoverageUnavailable);
}

#[test]
fn fake_frame_source_timeout_keeps_live_phase_until_stale_thresholds() {
    let start = Instant::now();
    let mut source = FakeFrameSource::supported();
    source.opened = true;
    let mut worker = fake_worker(source, true, start, events());
    worker.source_open = true;
    worker.output = Some(OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    });
    worker.profile_rect = Some(Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    });
    worker.session_epoch = Some(7);
    let mut controller = FakeCaptureAccess::unvalidated(7);
    controller.validated = true;
    controller.last_healthy_ms = Some(100);
    worker.controller = Some(controller);

    worker.capture_one(start + Duration::from_millis(2100), 2100, None);

    let controller = worker.controller.as_ref().unwrap();
    assert_eq!(controller.phase(4100), CapturePhase::Live);
    assert_eq!(controller.phase(4101), CapturePhase::Stale);
    assert_eq!(controller.phase(7101), CapturePhase::CoverageUnavailable);
}

#[test]
fn thirty_fake_structural_passes_admit_the_first_frame() {
    let start = Instant::now();
    let mut worker = calibrating_worker(start, 30, std::iter::repeat_n(true, 30));
    let gsi = GsiSnapshot {
        team: Some("radiant".to_owned()),
        session_epoch: Some(7),
        ..GsiSnapshot::default()
    };

    for index in 0..30_u64 {
        let at = start + Duration::from_millis(index * 33);
        worker.capture_one(at, index * 33, Some(&gsi));
        if index % 3 == 0 {
            worker.analysis_tick(index * 100, Some(&gsi));
        }
    }

    assert!(worker
        .controller
        .as_ref()
        .is_some_and(CaptureAccess::crop_visible));
    assert!(worker.latest_admitted.read().is_some());
    assert_eq!(worker.analyzer.structural_calls, 30);
    assert_eq!(worker.analyzer.calls, 0);
}

#[test]
fn a_structural_failure_resets_calibration_on_that_frame() {
    let start = Instant::now();
    let mut results = vec![true; 29];
    results.push(false);
    let mut worker = calibrating_worker(start, 30, results);
    let gsi = GsiSnapshot {
        team: Some("radiant".to_owned()),
        session_epoch: Some(7),
        ..GsiSnapshot::default()
    };

    for index in 0..30_u64 {
        let at_ms = index * 33;
        worker.capture_one(start + Duration::from_millis(at_ms), at_ms, Some(&gsi));
        if index % 3 == 0 {
            worker.analysis_tick(at_ms, Some(&gsi));
        }
    }

    assert_eq!(worker.analyzer.structural_calls, 30);
    assert_eq!(worker.analyzer.calls, 0);
    assert_eq!(worker.controller.as_ref().unwrap().structural_passes, 0);
    assert!(!worker.controller.as_ref().unwrap().crop_visible());
    assert!(worker.latest_admitted.read().is_none());
}

#[test]
fn unknown_team_keeps_visible_count_unknown() {
    let report = PixelReport {
        structural_ok: true,
        enemy_blobs: vec![Blob {
            x_milli: 400,
            y_milli: 600,
            area: 5,
        }],
    };
    assert_eq!(enemy_team(None), None);
    assert_eq!(visible_count(Some(&report), None, Coverage::Valid), None);
}

#[test]
fn unknown_team_reaches_risk_engine_as_unknown_visibility() {
    let start = Instant::now();
    let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
    let mut controller = FakeCaptureAccess::unvalidated(7);
    controller.validated = true;
    controller.last_healthy_ms = Some(0);
    worker.controller = Some(controller);
    worker.latest_admitted.replace(admitted_pixels(1, 0));
    let visible_samples = worker.risk.seen_visible.clone();

    worker.analysis_tick(0, Some(&GsiSnapshot::default()));

    assert_eq!(&*lock(&visible_samples), &[None]);
}

#[test]
fn stale_gsi_keeps_enemy_visibility_unknown() {
    let start = Instant::now();
    let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
    let mut controller = FakeCaptureAccess::unvalidated(7);
    controller.validated = true;
    controller.last_healthy_ms = Some(0);
    worker.controller = Some(controller);
    worker.latest_admitted.replace(admitted_pixels(1, 0));
    let visible_samples = worker.risk.seen_visible.clone();

    worker.analysis_tick(
        0,
        Some(&GsiSnapshot {
            team: Some("radiant".to_owned()),
            age_ms: Some(2000),
            ..GsiSnapshot::default()
        }),
    );
    worker.analysis_tick(
        100,
        Some(&GsiSnapshot {
            team: Some("radiant".to_owned()),
            age_ms: None,
            ..GsiSnapshot::default()
        }),
    );
    worker.analysis_tick(
        200,
        Some(&GsiSnapshot {
            team: Some("radiant".to_owned()),
            age_ms: Some(2001),
            ..GsiSnapshot::default()
        }),
    );

    assert_eq!(&*lock(&visible_samples), &[Some(1), None, None]);
}

#[test]
fn missing_resource_inputs_serialize_as_null() {
    let sample = resource_payload(None, None, None, None);

    for field in [
        "working_set_bytes",
        "cpu_percent",
        "gpu_local_bytes",
        "gpu_group_bytes",
        "gpu_util",
        "capture_fps",
        "frame_age_ms",
    ] {
        assert!(sample[field].is_null(), "{field} must remain unknown");
    }
}

#[test]
fn unsupported_output_still_emits_resource_samples() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut source = FakeFrameSource::supported();
    source.profile = None;
    source.opened = true;
    let captured_events = events();
    let event_records = captured_events.0.clone();
    let mut worker = fake_worker(source, true, start, captured_events);
    worker.source_open = true;
    worker.refresh_capture_profile(start, 0, None);
    assert_eq!(worker.phase(0), "unsupported");
    let mut sinks = vec![FakeFrameSink::default()];
    worker.publish_frame_to(start + STATUS_INTERVAL, 500, &mut sinks);
    assert!(sinks[0].messages.is_empty());
    worker.publish_status(start + STATUS_INTERVAL, STATUS_INTERVAL.as_millis() as u64);
    worker.publish_resource(start + RESOURCE_INTERVAL, 1000);

    let records = lock(&event_records);
    let status = records
        .iter()
        .find(|(event, _)| event == "capture://status")
        .map(|(_, payload)| payload)
        .expect("unsupported capture still publishes status");
    assert_eq!(status["phase"], "unsupported");
    let resource = records
        .iter()
        .find(|(event, _)| event == "resource://sample")
        .map(|(_, payload)| payload)
        .expect("unsupported capture still publishes resource state");
    assert!(resource["working_set_bytes"].is_null());
    assert!(resource["cpu_percent"].is_null());
}

#[test]
fn disabled_capture_stays_unsupported_without_opening_the_source() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let captured_events = events();
    let event_records = captured_events.0.clone();
    let mut worker = fake_worker(FakeFrameSource::supported(), false, start, captured_events);

    worker.cycle_at(start, 0);

    assert_eq!(worker.phase(0), "unsupported");
    assert!(!worker.source_open);
    assert!(!worker.source.opened);
    let records = lock(&event_records);
    assert!(records.iter().any(|(event, _)| event == "capture://status"));
    assert!(records
        .iter()
        .any(|(event, _)| event == "resource://sample"));
}

#[test]
fn risk_state_is_emitted_on_change_and_each_second_while_unsupported() {
    let start = Instant::now();
    let captured_events = events();
    let event_records = captured_events.0.clone();
    let mut worker = fake_worker(FakeFrameSource::supported(), false, start, captured_events);

    worker.analysis_tick(0, Some(&GsiSnapshot::default()));
    worker.analysis_tick(
        100,
        Some(&GsiSnapshot {
            alive: Some(true),
            age_ms: Some(0),
            in_match: true,
            ..GsiSnapshot::default()
        }),
    );
    worker.analysis_tick(
        200,
        Some(&GsiSnapshot {
            alive: Some(true),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        }),
    );
    worker.analysis_tick(
        1099,
        Some(&GsiSnapshot {
            alive: Some(true),
            age_ms: Some(0),
            ..GsiSnapshot::default()
        }),
    );
    worker.analysis_tick(
        1100,
        Some(&GsiSnapshot {
            alive: Some(true),
            age_ms: Some(0),
            in_match: true,
            ..GsiSnapshot::default()
        }),
    );

    let records = lock(&event_records);
    let risk_records = records
        .iter()
        .filter(|(event, _)| event == "risk://state")
        .collect::<Vec<_>>();
    assert_eq!(risk_records.len(), 3);
    assert_eq!(risk_records[1].1["meter"], 1);
    assert_eq!(risk_records[1].1["sources"], json!(["gsi"]));
    assert_eq!(risk_records[1].1["gsi_source"], true);
    assert_eq!(risk_records[1].1["vision_source"], false);
}

fn golden_risk_output(case: &Value) -> RiskOutput {
    let output = &case["output"];
    let event = |name: &str| match name {
        "enemy_missing" => RiskEvent::EnemyMissing,
        "risk_alert" => RiskEvent::RiskAlert,
        "risk_revision" => RiskEvent::RiskRevision,
        "risk_unavailable" => RiskEvent::RiskUnavailable,
        other => panic!("unknown golden event {other}"),
    };
    RiskOutput {
        meter: output["meter"]
            .as_u64()
            .map_or(Meter::Unknown, |level| Meter::Level(level as u8)),
        gsi_source: output["gsi_source"].as_bool().unwrap(),
        vision_source: output["vision_source"].as_bool().unwrap(),
        visible: output["visible"].as_u64().map(|v| v as u8),
        baseline: output["baseline"].as_u64().map(|v| v as u8),
        events: output["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| event(name.as_str().unwrap()))
            .collect(),
    }
}

/// Regression (fix/risk-hud-unavailable): the host emitted `meter: "unknown"` and
/// only a `sources` array, which the webview's parseRiskState rejects, so the HUD
/// pill read "Data not ready" for whole matches. The same golden file is parsed
/// by apps/desktop/tests/live.test.ts.
#[test]
fn risk_payload_matches_the_golden_shape_the_webview_parses() {
    let golden: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/risk-state-payloads.json"
    ))
    .unwrap();
    let cases = golden["cases"].as_array().unwrap();
    assert!(cases.len() >= 5);
    for case in cases {
        assert_eq!(
            risk_payload(&golden_risk_output(case)),
            case["payload"],
            "{}",
            case["name"]
        );
    }
}

#[test]
fn risk_source_state_names_the_reason_a_source_is_unknown() {
    let unknown = RiskOutput {
        meter: Meter::Unknown,
        gsi_source: false,
        vision_source: false,
        visible: None,
        baseline: None,
        events: Vec::new(),
    };
    let fresh = GsiSnapshot {
        alive: Some(true),
        age_ms: Some(0),
        in_match: true,
        ..GsiSnapshot::default()
    };
    let state = |gsi: Option<&GsiSnapshot>| {
        risk_source_state(
            &unknown,
            Coverage::Unavailable,
            gsi,
            Some("coverage_unavailable"),
        )
    };
    assert_eq!(state(None).gsi_reason, Some("gsi_absent"));
    let mut s = fresh.clone();
    s.alive = None;
    assert_eq!(state(Some(&s)).gsi_reason, Some("alive_unknown"));
    let mut s = fresh.clone();
    s.age_ms = None;
    assert_eq!(state(Some(&s)).gsi_reason, Some("age_unknown"));
    let mut s = fresh.clone();
    s.in_match = false;
    assert_eq!(state(Some(&s)).gsi_reason, Some("not_in_match"));
    let mut s = fresh.clone();
    s.age_ms = Some(kohbor_risk::rules::GSI_STALE_MS + 1);
    assert_eq!(state(Some(&s)).gsi_reason, Some("gsi_stale"));
    let blind = state(Some(&fresh));
    assert_eq!(blind.coverage, "unavailable");
    assert_eq!(blind.vision_reason, Some("coverage_unavailable"));
    assert_eq!(blind.meter_reason, Some("gsi_source_false"));

    let gsi_no_hp = RiskOutput {
        gsi_source: true,
        ..unknown.clone()
    };
    let state = risk_source_state(&gsi_no_hp, Coverage::Valid, Some(&fresh), None);
    assert_eq!(state.gsi_reason, None);
    assert_eq!(state.vision_reason, Some("count_unavailable"));
    assert_eq!(state.meter_reason, Some("no_hp_and_no_signal"));

    let known = RiskOutput {
        meter: Meter::Level(0),
        gsi_source: true,
        vision_source: true,
        visible: Some(4),
        baseline: Some(4),
        events: Vec::new(),
    };
    let state = risk_source_state(&known, Coverage::Valid, Some(&fresh), None);
    assert_eq!(
        (
            state.gsi_reason,
            state.vision_reason,
            state.meter_reason,
            state.meter
        ),
        (None, None, None, Some(0))
    );
}

#[test]
fn each_risk_event_occurrence_gets_one_line_with_clock_and_meter() {
    let output = RiskOutput {
        meter: Meter::Level(2),
        gsi_source: true,
        vision_source: true,
        visible: Some(2),
        baseline: Some(4),
        events: vec![
            RiskEvent::EnemyMissing,
            RiskEvent::RiskAlert,
            RiskEvent::RiskRevision,
            RiskEvent::RiskUnavailable,
        ],
    };
    let gsi = GsiSnapshot {
        game_clock_s: Some(754),
        age_ms: Some(120),
        ..GsiSnapshot::default()
    };
    let lines = risk_event_lines(&output, Some(&gsi));
    assert_eq!(
        lines.iter().map(|line| line.event).collect::<Vec<_>>(),
        [
            "enemy_missing",
            "risk_alert",
            "risk_revision",
            "risk_unavailable"
        ]
    );
    for line in &lines {
        assert_eq!(
            line,
            &RiskEventLine {
                event: line.event,
                meter: Some(2),
                game_clock_s: Some(754),
                gsi_age_ms: Some(120),
                visible: Some(2),
                baseline: Some(4),
            }
        );
    }
    // The names match the `risk://state` payload the webview reads.
    assert_eq!(
        risk_payload(&output)["events"],
        json!([
            "enemy_missing",
            "risk_alert",
            "risk_revision",
            "risk_unavailable"
        ])
    );

    // Unknown stays unknown: no meter, no GSI, no clock, never 0.
    let unknown = RiskOutput {
        meter: Meter::Unknown,
        visible: None,
        baseline: None,
        events: vec![RiskEvent::RiskUnavailable],
        ..output.clone()
    };
    assert_eq!(
        risk_event_lines(&unknown, None),
        [RiskEventLine {
            event: "risk_unavailable",
            meter: None,
            game_clock_s: None,
            gsi_age_ms: None,
            visible: None,
            baseline: None,
        }]
    );

    // No event, no line; one line per event otherwise.
    let quiet = RiskOutput {
        events: Vec::new(),
        ..output.clone()
    };
    assert_eq!(log_risk_events(&quiet, Some(&gsi)), 0);
    assert_eq!(log_risk_events(&output, Some(&gsi)), 4);
}

#[test]
fn snapshot_game_clock_is_read_and_negative_before_the_horn() {
    let clock = |value: Value| {
        GsiSnapshot::from_snapshot(
            &json!({"map": {"clock_time": {"value": value, "availability": "fresh"}}}),
        )
        .game_clock_s
    };
    assert_eq!(clock(json!(754)), Some(754));
    assert_eq!(clock(json!(-75)), Some(-75));
    assert_eq!(clock(Value::Null), None);
    assert_eq!(
        GsiSnapshot::from_snapshot(&json!({"map": null})).game_clock_s,
        None
    );
}

#[test]
fn risk_sources_are_logged_on_change_only() {
    let start = Instant::now();
    let mut worker = fake_worker(FakeFrameSource::supported(), false, start, events());
    let known = RiskOutput {
        meter: Meter::Level(0),
        gsi_source: true,
        vision_source: true,
        visible: Some(4),
        baseline: Some(4),
        events: Vec::new(),
    };
    let state = risk_source_state(&known, Coverage::Valid, None, None);
    assert!(worker.log_risk_sources(state.clone()));
    assert!(!worker.log_risk_sources(state.clone()));
    assert!(!worker.log_risk_sources(state));
    let blind = RiskOutput {
        meter: Meter::Unknown,
        vision_source: false,
        visible: None,
        baseline: None,
        ..known
    };
    let state = risk_source_state(&blind, Coverage::Stale, None, Some("coverage_stale"));
    assert!(worker.log_risk_sources(state.clone()));
    assert!(!worker.log_risk_sources(state));
}

#[test]
fn gsi_events_are_passed_once_per_key_without_refreshing_duplicates() {
    let start = Instant::now();
    let mut worker = fake_worker(FakeFrameSource::supported(), false, start, events());
    let gsi_event_batches = worker.risk.seen_gsi_events.clone();
    let original = GsiSnapshot {
        recent_events: vec![
            GsiEvent {
                id: "health_low",
                at_ms: 90,
            },
            GsiEvent {
                id: "health_danger",
                at_ms: 95,
            },
        ],
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };

    worker.analysis_tick(100, Some(&original));
    worker.analysis_tick(4000, Some(&original));
    let with_new_occurrence = GsiSnapshot {
        recent_events: vec![
            GsiEvent {
                id: "health_low",
                at_ms: 90,
            },
            GsiEvent {
                id: "health_danger",
                at_ms: 95,
            },
            GsiEvent {
                id: "health_low",
                at_ms: 3990,
            },
        ],
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };
    worker.analysis_tick(4000, Some(&with_new_occurrence));

    assert_eq!(
        &*lock(&gsi_event_batches),
        &[
            vec!["health_low", "health_danger"],
            vec![],
            vec!["health_low"],
        ]
    );
}

#[test]
fn stale_gsi_does_not_consume_events_and_a_new_epoch_readmits_a_key() {
    let start = Instant::now();
    let mut worker = fake_worker(FakeFrameSource::supported(), false, start, events());
    let batches = worker.risk.seen_gsi_events.clone();
    let event = GsiEvent {
        id: "health_low",
        at_ms: 90,
    };
    let stale = GsiSnapshot {
        recent_events: vec![event],
        age_ms: Some(2001),
        session_epoch: Some(1),
        ..GsiSnapshot::default()
    };
    let fresh = GsiSnapshot {
        age_ms: Some(0),
        ..stale.clone()
    };
    let next_match = GsiSnapshot {
        session_epoch: Some(2),
        ..fresh.clone()
    };

    worker.analysis_tick(100, Some(&stale));
    worker.analysis_tick(200, Some(&fresh));
    worker.analysis_tick(300, Some(&fresh));
    worker.analysis_tick(400, Some(&next_match));

    assert_eq!(
        &*lock(&batches),
        &[vec![], vec!["health_low"], vec![], vec!["health_low"]]
    );
}

#[test]
fn frame_subscribers_are_capped() {
    assert_eq!(MAX_FRAME_SUBSCRIBERS, 8);
}

#[test]
fn subscribing_again_from_one_webview_replaces_the_old_subscriber() {
    let mut subscribers = Vec::new();
    subscribe_frames(&mut subscribers, "control", FakeFrameSink::default());
    subscribe_frames(&mut subscribers, "control", FakeFrameSink::default());
    subscribe_frames(&mut subscribers, "other", FakeFrameSink::default());

    assert_eq!(stream_counts(&subscribers), (2, 0, 0));
    assert!(broadcast_frame(&mut subscribers, &[1]));
    assert!(subscribers.iter().all(|s| s.sink.messages.len() == 1));
}

#[test]
fn a_webview_that_does_not_acknowledge_gets_no_more_than_the_limit() {
    let mut subscribers = Vec::new();
    subscribe_frames(&mut subscribers, "control", FakeFrameSink::default());

    let sent: Vec<bool> = (0..5)
        .map(|_| broadcast_frame(&mut subscribers, &[1]))
        .collect();

    assert_eq!(MAX_FRAMES_IN_FLIGHT, 3);
    assert_eq!(sent, [true, true, true, false, false]);
    assert_eq!(subscribers[0].sink.messages.len(), 3);
    assert_eq!(stream_counts(&subscribers), (1, 3, 2));
}

#[test]
fn an_acknowledgement_frees_one_frame_of_its_own_webview_only() {
    let mut subscribers = Vec::new();
    subscribe_frames(&mut subscribers, "control", FakeFrameSink::default());
    for _ in 0..3 {
        broadcast_frame(&mut subscribers, &[1]);
    }

    ack_frame(&mut subscribers, "other");
    assert!(!broadcast_frame(&mut subscribers, &[1]));
    ack_frame(&mut subscribers, "control");
    assert!(broadcast_frame(&mut subscribers, &[1]));
    assert!(!broadcast_frame(&mut subscribers, &[1]));
}

#[test]
fn gsi_event_dedupe_set_is_bounded() {
    let start = Instant::now();
    let mut worker = fake_worker(FakeFrameSource::supported(), false, start, events());
    let recent_events = (700..1000)
        .map(|at_ms| GsiEvent {
            id: "health_low",
            at_ms,
        })
        .collect();
    let snapshot = GsiSnapshot {
        recent_events,
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };

    worker.analysis_tick(1000, Some(&snapshot));

    assert_eq!(worker.seen_gsi_event_keys.len(), MAX_SEEN_GSI_EVENT_KEYS);
}

#[test]
fn only_supported_health_events_are_passed_to_risk() {
    let start = Instant::now();
    let mut worker = fake_worker(FakeFrameSource::supported(), false, start, events());
    let gsi_event_batches = worker.risk.seen_gsi_events.clone();
    let snapshot = GsiSnapshot {
        recent_events: vec![
            GsiEvent {
                id: "health_low",
                at_ms: 100,
            },
            GsiEvent {
                id: "health_danger",
                at_ms: 200,
            },
            GsiEvent {
                id: "other",
                at_ms: 300,
            },
        ],
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };

    worker.analysis_tick(500, Some(&snapshot));

    assert_eq!(
        &*lock(&gsi_event_batches),
        &[vec!["health_low", "health_danger"]]
    );
}

#[test]
fn open_success_does_not_reset_retry_until_a_frame_grab_succeeds() {
    let start = Instant::now();
    let mut source = FakeFrameSource::supported();
    source.queue_frame(1);
    let mut worker = fake_worker(source, true, start, events());
    worker.retry.next = Some(Duration::from_secs(2));

    worker.ensure_source(start);

    assert_eq!(worker.retry.next, Some(Duration::from_secs(2)));
    worker.profile_rect = Some(Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    });
    worker.session_epoch = Some(7);
    worker.retry.next = Some(Duration::from_secs(4));
    worker.capture_one(start, 0, None);
    assert_eq!(worker.retry.next, None);
}

#[test]
fn capture_loop_reuses_the_bgra_grab_buffer() {
    let start = Instant::now();
    let mut source = FakeFrameSource::supported();
    source.queue_frame(1);
    source.queue_frame(2);
    let mut worker = fake_worker(source, true, start, events());
    worker.ensure_source(start);
    worker.profile_rect = Some(Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    });
    worker.session_epoch = Some(7);

    worker.capture_one(start, 0, None);
    worker.capture_one(start + Duration::from_millis(33), 33, None);

    assert_eq!(worker.source.grab_buffer_addresses.len(), 2);
    assert_eq!(worker.source.grab_buffer_capacities_on_entry[0], 0);
    assert!(worker.source.grab_buffer_capacities_on_entry[1] >= 4);
    assert_eq!(
        worker.source.grab_buffer_addresses[0],
        worker.source.grab_buffer_addresses[1]
    );
}

#[test]
fn dead_frame_subscribers_are_removed() {
    let mut subscribers = vec![
        FakeFrameSink {
            messages: Vec::new(),
            fail: true,
        },
        FakeFrameSink::default(),
    ];

    assert!(broadcast_frame(&mut subscribers, &[1, 2, 3]));
    assert_eq!(subscribers.len(), 1);
    assert_eq!(subscribers[0].messages, [vec![1, 2, 3]]);
}

#[test]
fn retry_backoff_doubles_and_caps_at_five_seconds() {
    let mut backoff = RetryBackoff::default();
    let delays = (0..6).map(|_| backoff.delay()).collect::<Vec<_>>();

    assert_eq!(
        delays,
        [
            Duration::from_millis(500),
            Duration::from_secs(1),
            Duration::from_secs(2),
            Duration::from_secs(4),
            Duration::from_secs(5),
            Duration::from_secs(5),
        ]
    );
    backoff.reset();
    assert_eq!(backoff.delay(), Duration::from_millis(500));
}

#[test]
fn capture_config_defaults_keep_unknown_geometry_and_proposal_unknown() {
    let config = CaptureConfig::default();
    assert_eq!(config.schema_version, 1);
    assert_eq!(config.crop, CropOffsets::default());
    assert_eq!(config.display_fps, 30);
    assert!(!config.paused);
    assert!(config.profile_rect.is_none());
    assert!(config.effective_rect.is_none());
    assert!(config.proposal.is_none());
    assert_eq!(config.proposal_status, ProposalStatus::None);
    assert!(!config.crop_confirmed);
}

#[test]
fn crop_offset_limits_are_inclusive_and_reject_outside_values() {
    assert!(validate_crop_offsets(CropOffsets {
        dx: 200,
        dy: -200,
        dw: 200,
        dh: -200,
    }));
    assert!(!validate_crop_offsets(CropOffsets {
        dx: 201,
        ..CropOffsets::default()
    }));
    assert!(!validate_crop_offsets(CropOffsets {
        dh: -201,
        ..CropOffsets::default()
    }));
}

#[test]
fn display_fps_accepts_only_the_three_contract_values() {
    assert_eq!(display_interval(10), Some(Duration::from_millis(100)));
    assert_eq!(display_interval(15), Some(Duration::from_nanos(66_666_667)));
    assert_eq!(display_interval(30), Some(Duration::from_nanos(33_333_334)));
    assert_eq!(display_interval(0), None);
    assert_eq!(display_interval(60), None);
}

#[test]
fn effective_crop_applies_offsets_to_profile_rect() {
    let profile = Rect {
        x: 0,
        y: 800,
        width: 280,
        height: 280,
    };
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    assert_eq!(
        effective_rect(
            profile,
            CropOffsets {
                dx: 0,
                dy: -1,
                dw: -4,
                dh: -4,
            },
            output,
        ),
        Some(Rect {
            x: 0,
            y: 799,
            width: 276,
            height: 276,
        })
    );
}

#[test]
fn effective_crop_rejects_small_large_and_out_of_output_rectangles() {
    let profile = Rect {
        x: 1800,
        y: 900,
        width: 292,
        height: 292,
    };
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    assert_eq!(
        effective_rect(
            profile,
            CropOffsets {
                dw: -229,
                dh: -229,
                ..CropOffsets::default()
            },
            output
        ),
        None
    );
    assert_eq!(
        effective_rect(
            profile,
            CropOffsets {
                dw: 109,
                dh: 109,
                ..CropOffsets::default()
            },
            output
        ),
        None
    );
    assert_eq!(
        effective_rect(profile, CropOffsets::default(), output),
        None
    );
}

#[test]
fn effective_crop_accepts_square_boundary_sizes_with_one_pixel_tolerance() {
    let profile = Rect {
        x: 100,
        y: 100,
        width: 200,
        height: 200,
    };
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    assert_eq!(
        effective_rect(
            profile,
            CropOffsets {
                dw: -136,
                dh: -135,
                ..CropOffsets::default()
            },
            output,
        ),
        Some(Rect {
            x: 100,
            y: 100,
            width: 64,
            height: 65,
        })
    );
    assert_eq!(
        effective_rect(
            profile,
            CropOffsets {
                dw: 200,
                dh: 199,
                ..CropOffsets::default()
            },
            output,
        ),
        Some(Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 399,
        })
    );
}

#[test]
fn config_patch_parser_rejects_null_unknown_and_wrongly_typed_fields() {
    for patch in [
        json!([]),
        json!({"paused": null}),
        json!({"display_fps": "15"}),
        json!({"crop": {"dx": 0, "dy": 0, "dw": 0, "dh": 0, "extra": 1}}),
        json!({"unknown": true}),
    ] {
        assert_eq!(
            parse_config_patch(patch),
            Err(CAPTURE_CONFIG_INVALID.to_owned())
        );
    }
    assert_eq!(
        parse_config_patch(json!({})),
        Ok(CaptureConfigPatch::default())
    );
}

#[test]
fn config_store_round_trip_persists_only_user_settings() {
    let dir = test_config_dir("round-trip");
    let store = CaptureConfigStore::open(dir.clone());
    let configured = store
        .set(CaptureConfigPatch {
            crop: Some(CropOffsets {
                dy: 12,
                dw: -12,
                dh: -12,
                ..CropOffsets::default()
            }),
            display_fps: Some(30),
            paused: Some(true),
        })
        .unwrap();
    store.set_proposal(
        Some(Rect {
            x: 4,
            y: 5,
            width: 280,
            height: 280,
        }),
        ProposalStatus::Found,
    );

    let loaded = CaptureConfigStore::open(dir.clone()).get();
    assert_eq!(loaded.crop, configured.crop);
    assert_eq!(loaded.display_fps, 30);
    assert!(!loaded.paused);
    assert!(loaded.proposal.is_none());
    assert_eq!(loaded.proposal_status, ProposalStatus::None);
    assert!(!loaded.crop_confirmed);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn corrupt_config_is_ignored_without_rewriting_the_file() {
    let dir = test_config_dir("corrupt");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(CAPTURE_CONFIG_FILE);
    std::fs::write(&path, b"not json").unwrap();
    let loaded = CaptureConfigStore::open(dir.clone()).get();
    assert_eq!(loaded, CaptureConfig::default());
    assert_eq!(std::fs::read(&path).unwrap(), b"not json");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn unsupported_config_schema_is_ignored_without_rewriting_the_file() {
    let dir = test_config_dir("unsupported-schema");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(CAPTURE_CONFIG_FILE);
    let bytes = br#"{"schema_version":2,"display_fps":30}"#;
    std::fs::write(&path, bytes).unwrap();
    let loaded = CaptureConfigStore::open(dir.clone()).get();
    assert_eq!(loaded, CaptureConfig::default());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn config_store_rejects_invalid_fps_without_persisting_it() {
    let dir = test_config_dir("invalid-fps");
    let store = CaptureConfigStore::open(dir.clone());
    assert_eq!(
        store.set(CaptureConfigPatch {
            display_fps: Some(60),
            ..CaptureConfigPatch::default()
        }),
        Err(CAPTURE_CONFIG_INVALID.to_owned())
    );
    assert!(!dir.join(CAPTURE_CONFIG_FILE).exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn config_store_bounds_the_effective_size_before_the_output_is_known() {
    let dir = test_config_dir("bounds-unknown-output");
    let store = CaptureConfigStore::open(dir.clone());
    for (dw, dh) in [(200, 200), (-217, -217), (-217, -216)] {
        assert_eq!(
            store.set(CaptureConfigPatch {
                crop: Some(CropOffsets {
                    dx: 0,
                    dy: 0,
                    dw,
                    dh
                }),
                ..CaptureConfigPatch::default()
            }),
            Err(CAPTURE_CONFIG_INVALID.to_owned()),
            "dw={dw} dh={dh}"
        );
    }
    assert!(!dir.join(CAPTURE_CONFIG_FILE).exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn config_store_empty_patch_does_not_overwrite_an_ignored_file() {
    let dir = test_config_dir("empty-patch");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(CAPTURE_CONFIG_FILE), b"not json").unwrap();
    let store = CaptureConfigStore::open(dir.clone());
    assert!(store.set(CaptureConfigPatch::default()).is_ok());
    assert_eq!(
        std::fs::read(dir.join(CAPTURE_CONFIG_FILE)).unwrap(),
        b"not json"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn config_store_clears_crop_confirmation_when_crop_changes() {
    let dir = test_config_dir("confirmation-reset");
    let store = CaptureConfigStore::open(dir.clone());
    store.confirm_crop().unwrap();
    let changed = store
        .set(CaptureConfigPatch {
            crop: Some(CropOffsets {
                dy: 1,
                ..CropOffsets::default()
            }),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    assert!(!changed.crop_confirmed);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn config_snapshot_returns_settings_and_revision_under_one_state_lock() {
    let dir = test_config_dir("snapshot");
    let store = CaptureConfigStore::open(dir.clone());
    let (_, initial_revision, _, _) = store.snapshot();
    let changed = store
        .set(CaptureConfigPatch {
            display_fps: Some(15),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    let (snapshot, revision, _, _) = store.snapshot();
    assert_eq!(snapshot, changed);
    assert_eq!(snapshot.display_fps, 15);
    assert_eq!(revision, initial_revision + 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn next_deadline_keeps_the_previous_phase_without_drift() {
    let start = Instant::now();
    let period = Duration::from_nanos(33_333_334);
    assert_eq!(
        next_deadline(start, start + Duration::from_millis(30), period),
        start + period
    );
}

#[test]
fn next_deadline_skips_expired_slots_to_the_first_future_tick() {
    let start = Instant::now();
    let period = Duration::from_millis(10);
    assert_eq!(
        next_deadline(start, start + Duration::from_millis(35), period),
        start + Duration::from_millis(40)
    );
}

#[test]
fn display_limiter_accepts_ninety_percent_of_the_selected_interval() {
    let start = Instant::now();
    let interval = Duration::from_millis(100);
    assert!(!display_ready(
        Some(start),
        start + Duration::from_millis(89),
        interval
    ));
    assert!(display_ready(
        Some(start),
        start + Duration::from_millis(90),
        interval
    ));
}

#[test]
fn duration_window_reports_only_observed_samples_in_the_last_second() {
    let start = Instant::now();
    let mut window = DurationWindow::default();
    assert_eq!(window.mean_ms(start), None);
    window.record(start, Duration::from_millis(3));
    window.record(start + Duration::from_millis(300), Duration::from_millis(7));
    assert_eq!(
        window.mean_ms(start + Duration::from_millis(500)),
        Some(5.0)
    );
    assert_eq!(window.mean_ms(start + Duration::from_secs(2)), None);
}

#[test]
fn crop_override_is_used_for_grab_analysis_and_transport_dimensions() {
    let start = Instant::now();
    let base = Rect {
        x: 100,
        y: 200,
        width: 100,
        height: 100,
    };
    let mut worker = worker_with_profile(start, base);
    worker
        .config
        .set(CaptureConfigPatch {
            crop: Some(CropOffsets {
                dx: 20,
                dy: 30,
                dw: -10,
                dh: -10,
            }),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    let gsi = GsiSnapshot {
        session_epoch: Some(7),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };
    worker.refresh_capture_profile(start, 0, Some(&gsi));
    let effective = Rect {
        x: 120,
        y: 230,
        width: 90,
        height: 90,
    };
    for sequence in 1..=STRUCTURAL_PASS_FRAMES {
        worker
            .source
            .queue_sized_frame(effective.width, effective.height, u64::from(sequence));
        let elapsed_ms = u64::from(sequence) * 33;
        worker.capture_one(
            start + Duration::from_millis(elapsed_ms),
            elapsed_ms,
            Some(&gsi),
        );
    }

    assert_eq!(
        worker.source.grabbed_rects.len(),
        STRUCTURAL_PASS_FRAMES as usize
    );
    assert!(worker
        .source
        .grabbed_rects
        .iter()
        .all(|rect| *rect == effective));
    assert_eq!(
        worker.analyzer.structural_input_sizes.last(),
        Some(&(90, 90, 360))
    );
    assert_eq!(worker.analyzer.calls, 0);
    worker.analysis_tick(1000, Some(&gsi));
    assert_eq!(worker.analyzer.input_sizes.last(), Some(&(90, 90, 360)));
    let admitted = worker
        .latest_admitted
        .read()
        .expect("validated crop admitted");
    let header = worker
        .header_codec
        .encode_header(&admitted, 0)
        .expect("effective dimensions fit transport header");
    assert_eq!(u16::from_le_bytes([header[8], header[9]]), 90);
    assert_eq!(u16::from_le_bytes([header[10], header[11]]), 90);
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn changing_crop_starts_a_new_generation_and_withholds_frames_until_validation() {
    let start = Instant::now();
    let profile = Rect {
        x: 100,
        y: 100,
        width: 64,
        height: 64,
    };
    let mut worker = worker_with_profile(start, profile);
    let gsi = GsiSnapshot {
        session_epoch: Some(7),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };
    for sequence in 1..=STRUCTURAL_PASS_FRAMES {
        worker.source.queue_sized_frame(64, 64, u64::from(sequence));
        let elapsed_ms = u64::from(sequence) * 33;
        worker.capture_one(
            start + Duration::from_millis(elapsed_ms),
            elapsed_ms,
            Some(&gsi),
        );
    }
    let old_generation = worker.controller.as_ref().unwrap().generation().unwrap();
    assert!(worker.latest_admitted.read().is_some());

    worker
        .config
        .set(CaptureConfigPatch {
            crop: Some(CropOffsets {
                dx: 10,
                ..CropOffsets::default()
            }),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    worker.refresh_capture_profile(start + Duration::from_secs(2), 2000, Some(&gsi));
    let new_generation = worker.controller.as_ref().unwrap().generation().unwrap();
    assert!(new_generation > old_generation);
    assert!(worker.latest_admitted.read().is_none());
    for sequence in 1..STRUCTURAL_PASS_FRAMES {
        worker
            .source
            .queue_sized_frame(64, 64, u64::from(sequence + 30));
        let elapsed_ms = 2000 + u64::from(sequence) * 33;
        worker.capture_one(
            start + Duration::from_millis(elapsed_ms),
            elapsed_ms,
            Some(&gsi),
        );
    }
    assert!(!worker.controller.as_ref().unwrap().crop_visible());
    assert!(worker.latest_admitted.read().is_none());

    worker.source.queue_sized_frame(64, 64, 100);
    worker.capture_one(start + Duration::from_millis(3000), 3000, Some(&gsi));

    assert!(worker.controller.as_ref().unwrap().crop_visible());
    assert!(worker.latest_admitted.read().is_some());
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn one_bad_structural_frame_does_not_reset_live_crop_or_confirm_streak() {
    let start = Instant::now();
    let rect = Rect {
        x: 20,
        y: 30,
        width: 64,
        height: 64,
    };
    let mut worker = worker_with_profile(start, rect);
    let controller = worker.controller.as_mut().unwrap();
    controller.validated = true;
    controller.generation = 3;
    controller.last_healthy_ms = Some(0);
    worker.consecutive_passes = STRUCTURAL_PASS_FRAMES;
    worker.analyzer.structural_results = (0..30).map(|index| index != 14).collect();
    for sequence in 1_u64..=30 {
        worker.source.queue_sized_frame(64, 64, sequence);
        let elapsed_ms = sequence * 33;
        worker.capture_one(start + Duration::from_millis(elapsed_ms), elapsed_ms, None);
    }

    assert!(worker.controller.as_ref().unwrap().crop_visible());
    assert_eq!(worker.consecutive_passes, STRUCTURAL_PASS_FRAMES);
    assert_eq!(worker.phase(990), "live");
    assert_eq!(worker.controller.as_ref().unwrap().structural_failures, 0);
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn sixty_one_bad_structural_frames_invalidate_the_live_crop() {
    let start = Instant::now();
    let rect = Rect {
        x: 20,
        y: 30,
        width: 64,
        height: 64,
    };
    let mut worker = worker_with_profile(start, rect);
    let controller = worker.controller.as_mut().unwrap();
    controller.validated = true;
    controller.generation = 3;
    controller.last_healthy_ms = Some(0);
    worker.analyzer.structural_results = std::iter::repeat_n(false, 61).collect();
    for sequence in 1_u64..=61 {
        worker.source.queue_sized_frame(64, 64, sequence);
        let elapsed_ms = sequence * 33;
        worker.capture_one(start + Duration::from_millis(elapsed_ms), elapsed_ms, None);
    }

    assert_eq!(STRUCTURAL_FAIL_FRAMES, 60);
    assert!(!worker.controller.as_ref().unwrap().crop_visible());
    assert!(worker.latest_admitted.read().is_none());
    assert_eq!(worker.phase(2013), "lost");
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn access_lost_recovery_stays_unavailable_until_thirty_passes() {
    let start = Instant::now();
    let rect = Rect {
        x: 20,
        y: 30,
        width: 64,
        height: 64,
    };
    let mut worker = worker_with_profile(start, rect);
    let controller = worker.controller.as_mut().unwrap();
    controller.validated = true;
    controller.generation = 3;
    controller.last_healthy_ms = Some(0);
    worker
        .source
        .grabs
        .push_back((Grab::AccessLost, Vec::new()));
    worker.capture_one(start, 10, None);
    assert_eq!(worker.phase_reason(10), Some("access_lost"));
    assert!(!worker.source_open);

    let reopened_at = start + Duration::from_millis(500);
    worker.ensure_source(reopened_at);
    let gsi = GsiSnapshot {
        session_epoch: Some(7),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };
    worker.refresh_capture_profile(reopened_at, 500, Some(&gsi));
    for sequence in 1..STRUCTURAL_PASS_FRAMES {
        worker.source.queue_sized_frame(64, 64, u64::from(sequence));
        let elapsed_ms = 500 + u64::from(sequence) * 33;
        worker.capture_one(
            start + Duration::from_millis(elapsed_ms),
            elapsed_ms,
            Some(&gsi),
        );
    }
    assert!(!worker.controller.as_ref().unwrap().crop_visible());
    assert!(worker.latest_admitted.read().is_none());

    worker.source.queue_sized_frame(64, 64, 100);
    worker.capture_one(start + Duration::from_millis(1600), 1600, Some(&gsi));
    assert!(worker.controller.as_ref().unwrap().crop_visible());
    assert!(worker.latest_admitted.read().is_some());
    assert_eq!(worker.phase(1600), "live");
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn missing_game_window_recovers_to_calibrating_when_it_returns() {
    let start = Instant::now();
    let rect = Rect {
        x: 20,
        y: 30,
        width: 64,
        height: 64,
    };
    let mut worker = worker_with_profile(start, rect);
    worker.source.window = None;
    let gsi = GsiSnapshot {
        session_epoch: Some(7),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };
    worker.refresh_capture_profile(start + Duration::from_millis(10), 10, Some(&gsi));
    assert_eq!(worker.phase(10), "unsupported");
    assert_eq!(worker.phase_reason(10), Some("no_game_window"));

    worker.source.window = Some(Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    });
    worker.refresh_capture_profile(start + Duration::from_millis(20), 20, Some(&gsi));

    assert_eq!(worker.phase(20), "calibrating");
    assert_eq!(worker.phase_reason(20), Some("calibrating"));
    assert!(!worker.controller.as_ref().unwrap().crop_visible());
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn open_errors_back_off_and_a_good_frame_resets_the_next_failure_delay() {
    let start = Instant::now();
    let mut source = FakeFrameSource::supported();
    source.profile = Some((
        Rect {
            x: 20,
            y: 30,
            width: 64,
            height: 64,
        },
        "fake-profile".to_owned(),
    ));
    source.open_error = Some(OpenError::Os("fake open error".to_owned()));
    let mut worker = fake_worker(source, true, start, events());
    worker.ensure_source(start);
    assert_eq!(worker.next_open_at, start + Duration::from_millis(500));
    worker.ensure_source(start + Duration::from_millis(499));
    assert_eq!(worker.source.open_calls, 1);
    worker.ensure_source(start + Duration::from_millis(500));
    assert_eq!(worker.next_open_at, start + Duration::from_millis(1500));
    assert_eq!(worker.retry.next, Some(Duration::from_secs(2)));

    worker.source.open_error = None;
    let reopened_at = start + Duration::from_millis(1500);
    worker.ensure_source(reopened_at);
    let gsi = GsiSnapshot {
        session_epoch: Some(7),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };
    worker.refresh_capture_profile(reopened_at, 1500, Some(&gsi));
    worker.source.queue_sized_frame(64, 64, 1);
    worker.capture_one(reopened_at, 1500, Some(&gsi));
    assert_eq!(worker.retry.next, None);

    worker
        .source
        .grabs
        .push_back((Grab::AccessLost, Vec::new()));
    worker.capture_one(reopened_at + Duration::from_millis(10), 1510, Some(&gsi));
    assert_eq!(
        worker.next_open_at,
        reopened_at + Duration::from_millis(510)
    );
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn crop_proposal_uses_highest_confidence_above_threshold_without_applying_it() {
    let start = Instant::now();
    let profile = Rect {
        x: 100,
        y: 200,
        width: 64,
        height: 64,
    };
    let mut worker = worker_with_profile(start, profile);
    let old_crop = worker.config.get().crop;
    worker.config.request_proposal();
    worker.start_proposal_if_requested();
    let search = Rect {
        x: 52,
        y: 152,
        width: 160,
        height: 160,
    };
    let proposals = Arc::new(Mutex::new(VecDeque::from([
        Some(FrameProposal {
            x: 5,
            y: 10,
            width: 64,
            height: 64,
            confidence_milli: 650,
        }),
        Some(FrameProposal {
            x: 10,
            y: 20,
            width: 70,
            height: 64,
            confidence_milli: 850,
        }),
        Some(FrameProposal {
            x: 1,
            y: 1,
            width: 64,
            height: 64,
            confidence_milli: 600,
        }),
        Some(FrameProposal {
            x: 20,
            y: 20,
            width: 64,
            height: 64,
            confidence_milli: 810,
        }),
        None,
    ])));
    let inputs = Arc::new(Mutex::new(Vec::new()));
    worker.proposer = Box::new(FakeFrameProposer {
        proposals,
        inputs: inputs.clone(),
    });
    for sequence in 1..=CROP_SEARCH_MAX_FRAMES {
        worker
            .source
            .queue_sized_frame(160, 160, u64::from(sequence));
        worker.capture_proposal_frame(
            start + Duration::from_millis(u64::from(sequence) * 10),
            u64::from(sequence) * 10,
        );
    }

    let config = worker.config.get();
    assert_eq!(config.proposal_status, ProposalStatus::Found);
    assert_eq!(
        config.proposal,
        Some(ScreenRect {
            x: 62,
            y: 172,
            width: 64,
            height: 64,
        })
    );
    assert_eq!(config.crop, old_crop);
    assert_eq!(worker.grab_total, 5);
    assert_eq!(
        worker.source.grabbed_rects,
        vec![search; CROP_SEARCH_MAX_FRAMES as usize]
    );
    assert_eq!(
        lock(&inputs).as_slice(),
        &vec![(160, 160, 640); CROP_SEARCH_MAX_FRAMES as usize]
    );
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn crop_proposal_keeps_the_saved_confirmed_crop_when_no_frame_qualifies() {
    let start = Instant::now();
    let profile = Rect {
        x: 0,
        y: 800,
        width: 280,
        height: 280,
    };
    let mut worker = worker_with_profile(start, profile);
    let crop = CropOffsets {
        dx: 2,
        dy: 0,
        dw: -2,
        dh: -2,
    };
    worker
        .config
        .set(CaptureConfigPatch {
            crop: Some(crop),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    let confirmed = worker.config.confirm_crop().unwrap();
    worker.invalidate_for_user(0);
    let gsi = GsiSnapshot {
        session_epoch: Some(7),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    };
    worker.refresh_capture_profile(start, 0, Some(&gsi));
    assert_eq!(
        worker.profile_rect.map(ScreenRect::from),
        confirmed.effective_rect
    );
    let settings_path = worker.config.data_dir.join(CAPTURE_CONFIG_FILE);
    let mut original_bytes = std::fs::read(&settings_path).unwrap();
    // Distinguish no write from an atomic rewrite of the same settings.
    original_bytes.push(b'\n');
    std::fs::write(&settings_path, &original_bytes).unwrap();

    let searching = worker.config.request_proposal();
    assert_eq!(searching.proposal_status, ProposalStatus::Searching);
    assert!(searching.proposal.is_none());
    assert_eq!(searching.crop, crop);
    assert!(searching.crop_confirmed);
    assert_eq!(searching.effective_rect, confirmed.effective_rect);
    assert_eq!(std::fs::read(&settings_path).unwrap(), original_bytes);

    worker.start_proposal_if_requested();
    let marginal = |confidence_milli| {
        Some(FrameProposal {
            x: 0,
            y: 48,
            width: 280,
            height: 280,
            confidence_milli,
        })
    };
    let proposals = Arc::new(Mutex::new(VecDeque::from([
        marginal(600),
        marginal(379),
        None,
        None,
        None,
    ])));
    worker.proposer = Box::new(FakeFrameProposer {
        proposals,
        inputs: Arc::new(Mutex::new(Vec::new())),
    });
    for sequence in 1..=CROP_SEARCH_MAX_FRAMES {
        worker
            .source
            .queue_sized_frame(328, 328, u64::from(sequence));
        worker.capture_proposal_frame(start, u64::from(sequence));
    }

    let config = worker.config.get();
    assert_eq!(config.proposal_status, ProposalStatus::NotFound);
    assert!(config.proposal.is_none());
    assert_eq!(worker.grab_total, u64::from(CROP_SEARCH_MAX_FRAMES));
    assert_eq!(config.crop, crop);
    assert!(config.crop_confirmed);
    assert_eq!(config.effective_rect, confirmed.effective_rect);
    assert_eq!(
        worker.profile_rect.map(ScreenRect::from),
        confirmed.effective_rect
    );
    assert_eq!(std::fs::read(&settings_path).unwrap(), original_bytes);
    let reopened = CaptureConfigStore::open(worker.config.data_dir.clone()).get();
    assert_eq!(reopened.crop, crop);
    assert!(reopened.crop_confirmed);
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn accepting_crop_proposal_applies_offsets_and_confirms_crop() {
    let dir = test_config_dir("accept-proposal");
    let store = CaptureConfigStore::open(dir.clone());
    let profile = Rect {
        x: 100,
        y: 200,
        width: 64,
        height: 64,
    };
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    store.set_profile(profile, output);
    store.set_proposal(
        Some(Rect {
            x: 62,
            y: 172,
            width: 64,
            height: 64,
        }),
        ProposalStatus::Found,
    );

    let accepted = store.accept_proposal().unwrap();

    assert_eq!(
        accepted.crop,
        CropOffsets {
            dx: -38,
            dy: -28,
            dw: 0,
            dh: 0
        }
    );
    assert_eq!(
        accepted.effective_rect,
        Some(ScreenRect {
            x: 62,
            y: 172,
            width: 64,
            height: 64,
        })
    );
    assert!(accepted.crop_confirmed);
    assert!(accepted.proposal.is_none());
    assert_eq!(accepted.proposal_status, ProposalStatus::None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn proposal_search_rectangle_is_inflated_and_clamped_to_output() {
    let profile = Rect {
        x: 0,
        y: 1000,
        width: 64,
        height: 64,
    };
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    assert_eq!(
        inflated_search_rect(profile, output),
        Some(Rect {
            x: 0,
            y: 952,
            width: 112,
            height: 128,
        })
    );
}

#[test]
fn paused_capture_sends_no_frames_reports_unavailable_and_keeps_resource_samples() {
    let start = Instant::now();
    let rect = Rect {
        x: 20,
        y: 30,
        width: 64,
        height: 64,
    };
    let mut worker = worker_with_profile(start, rect);
    worker
        .config
        .set(CaptureConfigPatch {
            display_fps: Some(10),
            paused: Some(true),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    worker.source.queue_sized_frame(64, 64, 1);
    let records = worker.events.0.clone();

    worker.cycle_at(start, 0);
    let mut sinks = vec![FakeFrameSink::default()];
    worker.publish_frame_to(start, 0, &mut sinks);

    assert!(worker.source.grabbed_rects.is_empty());
    assert!(sinks[0].messages.is_empty());
    assert_eq!(
        lock(&worker.risk.seen_coverage).as_slice(),
        &[Coverage::Unavailable]
    );
    let records = lock(&records);
    assert!(records
        .iter()
        .any(|(event, _)| event == "resource://sample"));
    let status = records
        .iter()
        .find(|(event, _)| event == "capture://status")
        .map(|(_, payload)| payload)
        .expect("paused status is emitted");
    assert_eq!(status["display_fps"], 10);
    assert_eq!(status["paused"], true);
    assert_eq!(status["phase_reason"], "paused");
    assert!(status["grab_ms_mean"].is_null());
    assert!(status["analysis_ms_mean"].is_null());
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn unknown_status_keeps_capture_measurements_null() {
    let status = unknown_capture_status();
    assert_eq!(status["crop_confirmed"], false);
    assert_eq!(status["display_fps"], 30);
    assert_eq!(status["paused"], false);
    assert!(status["phase_reason"].is_null());
    assert!(status["grab_ms_mean"].is_null());
    assert!(status["analysis_ms_mean"].is_null());
    assert!(status["grab_fps"].is_null());
    assert!(status["sent_total"].is_null());
    assert!(status["grab_total"].is_null());
}

#[test]
fn resetting_crop_clears_confirmation_even_when_offsets_are_already_zero() {
    let dir = test_config_dir("reset-crop");
    let store = CaptureConfigStore::open(dir.clone());
    store.confirm_crop().unwrap();
    let reset = store.reset_crop().unwrap();
    assert_eq!(reset.crop, CropOffsets::default());
    assert!(!reset.crop_confirmed);
    assert_eq!(reset.proposal_status, ProposalStatus::None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn preview_pacing_sustains_twenty_eight_fps_with_windows_timer_jitter() {
    // Pure simulation of the fallback waiter: sleep rounds up to a 15.6 ms quantum,
    // then the final <= 2 ms tail spins. Grab work cycles through 2..=16 ms.
    let start = Instant::now();
    let period = display_interval(30).unwrap();
    let quantum_ns = Duration::from_micros(15_600).as_nanos();
    let mut now = start;
    let mut deadline = start;
    let mut limiter = DisplayLimiter::new(start);
    let mut grabs = 0_u64;
    let mut sent = 0_u64;
    while now.duration_since(start) < Duration::from_secs(10) {
        grabs += 1;
        if limiter.can_send(now, grabs, true) {
            limiter.record_sent(now, grabs);
            sent += 1;
        }
        let finished = now + Duration::from_millis(2 + (grabs * 7) % 15);
        deadline = next_deadline(deadline, finished, period);
        let sleep_ns = deadline
            .saturating_duration_since(finished)
            .saturating_sub(PACER_SPIN_TAIL)
            .as_nanos();
        let rounded_sleep_ns = sleep_ns.div_ceil(quantum_ns) * quantum_ns;
        let wake = finished + Duration::from_nanos(rounded_sleep_ns as u64);
        now = wake.max(deadline);
    }
    crate::log_info!(
        "capture_host",
        "preview_simulation",
        format!(
            "preview simulation: grabs={grabs}, sent={sent}, fps={:.1}, seconds=10",
            sent as f64 / 10.0
        )
    );
    assert!(
        sent >= 280,
        "only {sent} frames sent in 10 simulated seconds"
    );
}

#[test]
fn non_square_config_is_rejected_before_and_after_output_is_known() {
    let dir = test_config_dir("non-square");
    let store = CaptureConfigStore::open(dir.clone());
    let patch = CaptureConfigPatch {
        crop: Some(CropOffsets {
            dw: -12,
            dh: -18,
            ..CropOffsets::default()
        }),
        ..CaptureConfigPatch::default()
    };
    assert_eq!(
        store.set(patch.clone()),
        Err(CAPTURE_CONFIG_INVALID.to_owned())
    );
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    let (profile, name) = kohbor_capture_native::profile_rect(&output).unwrap();
    assert_eq!(name, "p1080-default-v3");
    assert_eq!(
        profile,
        Rect {
            x: 0,
            y: 800,
            width: 280,
            height: 280
        }
    );
    store.set_profile(profile, output);
    store.request_proposal();
    let before = store.snapshot();
    assert_eq!(store.set(patch), Err(CAPTURE_CONFIG_INVALID.to_owned()));
    assert_eq!(store.snapshot(), before);
    assert!(store.take_proposal_request());
    let valid = store
        .set(CaptureConfigPatch {
            crop: Some(CropOffsets {
                dw: -12,
                dh: -11,
                ..CropOffsets::default()
            }),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    assert_eq!(valid.effective_rect.unwrap().width, 268);
    assert_eq!(valid.effective_rect.unwrap().height, 269);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn non_square_persisted_crop_is_ignored_without_rewriting() {
    let dir = test_config_dir("non-square-persisted");
    std::fs::create_dir_all(&dir).unwrap();
    let bytes = br#"{"schema_version":1,"crop":{"dx":0,"dy":0,"dw":-12,"dh":-18},"display_fps":30,"crop_confirmed":true}"#;
    let path = dir.join(CAPTURE_CONFIG_FILE);
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(
        CaptureConfigStore::open(dir.clone()).get(),
        CaptureConfig::default()
    );
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn proposal_squaring_shrinks_to_shorter_side_and_preserves_top_left() {
    let search = Rect {
        x: 0,
        y: 749,
        width: 328,
        height: 328,
    };
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    for (width, height, expected_width, expected_height) in [
        (280, 274, 274, 274),
        (274, 280, 274, 274),
        (280, 279, 280, 279),
    ] {
        assert_eq!(
            absolute_proposal(
                search,
                output,
                FrameProposal {
                    x: 2,
                    y: 48,
                    width,
                    height,
                    confidence_milli: 900,
                }
            ),
            Some(Rect {
                x: 2,
                y: 797,
                width: expected_width,
                height: expected_height
            })
        );
    }
}

#[test]
fn full_analysis_runs_at_ten_hz_on_latest_admitted_pixels() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = worker_with_profile(
        start,
        Rect {
            x: 100,
            y: 200,
            width: 64,
            height: 64,
        },
    );
    let controller = worker.controller.as_mut().unwrap();
    controller.validated = true;
    controller.last_healthy_ms = Some(0);
    worker.gsi = GsiView::new(|| GsiSnapshot {
        team: Some("radiant".to_owned()),
        session_epoch: Some(7),
        game_phase: Some(GamePhase::Pregame),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    });
    let period = display_interval(30).unwrap();
    for index in 0..30_u32 {
        worker
            .source
            .queue_sized_frame(64, 64, u64::from(index + 1));
        let at = start + period * index;
        worker.cycle_at(at, at.duration_since(start).as_millis() as u64);
    }
    assert_eq!(worker.analyzer.structural_calls, 30);
    assert_eq!(worker.analyzer.calls, 10);
    assert_eq!(
        worker.analyzer.input_first_bytes,
        (0..10).map(|index| Some(1 + index * 3)).collect::<Vec<_>>()
    );
    assert_eq!(worker.grab_total, 30);
    worker.paused = true;
    worker.analysis_tick(1000, None);
    assert_eq!(worker.analyzer.calls, 10);
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn timeout_produces_no_new_grab_or_send_and_totals_survive_frame_reset() {
    let _status_gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = worker_with_profile(
        start,
        Rect {
            x: 100,
            y: 200,
            width: 64,
            height: 64,
        },
    );
    let controller = worker.controller.as_mut().unwrap();
    controller.validated = true;
    controller.last_healthy_ms = Some(0);
    let mut sinks = vec![FakeFrameSink::default()];
    worker.source.queue_sized_frame(64, 64, 1);
    worker.capture_one(start, 0, None);
    worker.publish_frame_to(start, 0, &mut sinks);
    worker.capture_one(start + DISPLAY_INTERVAL, 33, None);
    worker.publish_frame_to(start + DISPLAY_INTERVAL, 33, &mut sinks);
    worker.publish_status(start + Duration::from_secs(1), 1000);
    let status = lock(&worker.events.0).last().unwrap().1.clone();
    assert_eq!(status["grab_fps"], 1);
    assert_eq!(status["fps_measured"], 1);
    assert_eq!(status["grab_total"], 1);
    assert_eq!(status["sent_total"], 1);
    worker.clear_frames();
    worker.source.queue_sized_frame(64, 64, 2);
    worker.capture_one(start + Duration::from_millis(1100), 1100, None);
    worker.publish_frame_to(start + Duration::from_millis(1100), 1100, &mut sinks);
    worker.publish_status(start + Duration::from_millis(2100), 2100);
    let status = lock(&worker.events.0).last().unwrap().1.clone();
    assert_eq!(status["grab_total"], 2);
    assert_eq!(status["sent_total"], 2);
    assert_eq!(sinks[0].messages.len(), 2);
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

type Fix2Worker = CaptureHostWorker<
    FakeFrameSource,
    FakeCaptureAccess,
    FakeAnalyzer,
    FakeRisk,
    FakeEvents,
    MvpFrameHeaderCodec,
>;

fn fix2_worker(start: Instant) -> Fix2Worker {
    let output = OutputInfo {
        output_id: 4,
        width: 1920,
        height: 1080,
        dpi: 96,
    };
    let (rect, name) = kohbor_capture_native::profile_rect(&output).unwrap();
    let mut worker = worker_with_profile(start, rect);
    worker.source.profile.as_mut().unwrap().1 = name.to_owned();
    worker.gsi = GsiView::new(|| GsiSnapshot {
        team: Some("radiant".to_owned()),
        session_epoch: Some(7),
        game_phase: Some(GamePhase::Pregame),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    });
    worker
}

fn fix2_assert_revalidated(
    worker: &mut Fix2Worker,
    start: Instant,
    at_ms: u64,
    old_generation: u64,
) {
    let mut sinks = vec![FakeFrameSink::default()];
    for index in 0..30_u64 {
        let profile = worker.source.profile.as_ref().unwrap().0;
        worker
            .source
            .queue_sized_frame(profile.width, profile.height, 100 + index);
        let ms = at_ms + index * 34;
        worker.cycle_at(start + Duration::from_millis(ms), ms);
        worker.publish_frame_to(start + Duration::from_millis(ms), ms, &mut sinks);
        if index < 29 {
            assert_ne!(worker.phase(ms), "live");
            assert!(worker.latest_admitted.read().is_none());
            assert!(sinks[0].messages.is_empty());
        }
    }
    assert_eq!(worker.phase(at_ms + 29 * 34), "live");
    assert!(worker.controller.as_ref().unwrap().generation().unwrap() > old_generation);
    assert_eq!(sinks[0].messages.len(), 1);
}

#[test]
fn fake_capture_frames_do_not_emit_per_frame_log_lines() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);

    // The fake source supplies thirty frames while the worker completes its
    // crop revalidation; only one admitted frame is published at the end.
    let entries =
        crate::logging::collect_test_logs(|| fix2_assert_revalidated(&mut worker, start, 0, 0));
    let capture_entries: Vec<_> = entries
        .iter()
        .filter(|entry| entry.module == "capture_host")
        .collect();
    assert!(capture_entries
        .iter()
        .any(|entry| entry.event == "status_changed"));
    assert!(capture_entries.len() < 30);
    assert!(capture_entries
        .iter()
        .all(|entry| !entry.event.contains("frame")));
    let _ = fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn occlusion_logs_changes_including_reset_to_unknown_only_once() {
    let start = Instant::now();
    let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
    let entries = crate::logging::collect_test_logs(|| {
        worker.set_occlusion(Some(true));
        worker.set_occlusion(Some(true));
        worker.set_occlusion(Some(false));
        worker.set_occlusion(None);
        worker.set_occlusion(None);
    });
    let states: Vec<_> = entries
        .iter()
        .filter(|entry| entry.event == "occlusion_changed")
        .map(|entry| entry.fields["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["occluded", "visible", "unknown"]);
}

#[test]
fn fix2_owner_invalidate_nudge_confirm_recovers_after_thirty_passes() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    fix2_assert_revalidated(&mut worker, start, 0, 0);
    let generation = worker.controller.as_ref().unwrap().generation().unwrap();
    worker.config.invalidate_user();
    worker.invalidate_for_user(1100);
    worker.cycle_at(start + Duration::from_millis(1100), 1100);
    assert_eq!(worker.phase(1100), "unsupported");
    assert_eq!(worker.phase_reason(1100), Some("user_invalidated"));
    worker
        .config
        .set(CaptureConfigPatch {
            crop: Some(CropOffsets {
                dx: 1,
                ..CropOffsets::default()
            }),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    worker.config.confirm_crop().unwrap();
    fix2_assert_revalidated(&mut worker, start, 1200, generation);
}

#[test]
fn fix2_no_game_window_has_distinct_reason_and_recovers() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    let window = worker.source.window.take();
    worker.cycle_at(start, 0);
    assert_eq!(worker.phase(0), "unsupported");
    assert_eq!(worker.phase_reason(0), Some("no_game_window"));
    let generation = worker.controller.as_ref().unwrap().generation().unwrap();
    worker.source.window = window;
    fix2_assert_revalidated(&mut worker, start, 100, generation);
}

#[test]
fn fix2_invalid_crop_for_output_has_distinct_reason_and_reset_recovers() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    worker.config.clear_profile();
    worker
        .config
        .set(CaptureConfigPatch {
            crop: Some(CropOffsets {
                dx: -100,
                ..CropOffsets::default()
            }),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    worker.cycle_at(start, 0);
    assert_eq!(worker.phase(0), "unsupported");
    assert_eq!(worker.phase_reason(0), Some("crop_out_of_bounds"));
    let generation = worker.controller.as_ref().unwrap().generation().unwrap();
    worker.config.reset_crop().unwrap();
    fix2_assert_revalidated(&mut worker, start, 100, generation);
}

#[test]
fn fix2_1440p_has_distinct_reason_and_resolution_return_recovers() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    let output = worker.source.output;
    let profile = worker.source.profile.take();
    worker.source.output = Some(OutputInfo {
        width: 2560,
        height: 1440,
        ..output.unwrap()
    });
    worker.cycle_at(start, 0);
    assert_eq!(worker.phase(0), "unsupported");
    assert_eq!(worker.phase_reason(0), Some("unsupported_resolution"));
    let generation = worker.controller.as_ref().unwrap().generation().unwrap();
    worker.source.output = output;
    worker.source.profile = profile;
    fix2_assert_revalidated(&mut worker, start, 600, generation);
    assert!(worker.source.open_calls > 0);
}

#[test]
fn fix2_controller_rejection_has_crop_reason_and_recovers() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    worker.controller.as_mut().unwrap().reject_begin = true;
    worker.profile_rect = None;
    worker.cycle_at(start, 0);
    assert_eq!(worker.phase_reason(0), Some("crop_out_of_bounds"));
    worker.controller.as_mut().unwrap().reject_begin = false;
    let generation = worker.controller.as_ref().unwrap().generation().unwrap();
    fix2_assert_revalidated(&mut worker, start, 100, generation);
}

#[test]
fn fix2_disabled_capture_has_distinct_reason() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    worker.capture_enabled = false;
    worker.cycle_at(start, 0);
    assert_eq!(worker.phase(0), "unsupported");
    assert_eq!(worker.phase_reason(0), Some("capture_disabled"));
    assert!(worker.source.grabbed_rects.is_empty());
}

#[test]
fn fix2_each_layout_action_retries_even_when_crop_is_unchanged() {
    let _gate = lock(&STATUS_TEST_GATE);
    for action in ["retry", "same_crop", "reset", "accept", "confirm"] {
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        worker.config.confirm_crop().unwrap();
        fix2_assert_revalidated(&mut worker, start, 0, 0);
        let generation = worker.controller.as_ref().unwrap().generation().unwrap();
        worker.config.invalidate_user();
        worker.cycle_at(start + Duration::from_millis(1100), 1100);
        assert_eq!(
            worker.phase_reason(1100),
            Some("user_invalidated"),
            "{action}"
        );
        match action {
            "retry" => {
                worker.config.retry();
            }
            "same_crop" => {
                worker
                    .config
                    .set(CaptureConfigPatch {
                        crop: Some(CropOffsets::default()),
                        ..CaptureConfigPatch::default()
                    })
                    .unwrap();
            }
            "reset" => {
                worker.config.reset_crop().unwrap();
            }
            "accept" => {
                let profile = worker.source.profile.as_ref().unwrap().0;
                worker
                    .config
                    .set_proposal(Some(profile), ProposalStatus::Found);
                worker.config.accept_proposal().unwrap();
            }
            "confirm" => {
                worker.config.confirm_crop().unwrap();
            }
            _ => unreachable!(),
        }
        assert_eq!(worker.config.get().crop, CropOffsets::default());
        fix2_assert_revalidated(&mut worker, start, 1200, generation);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }
}

#[test]
fn fix2_fps_pause_and_rejected_patch_do_not_clear_user_invalidation() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    worker.config.invalidate_user();
    worker
        .config
        .set(CaptureConfigPatch {
            display_fps: Some(15),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    worker.cycle_at(start, 0);
    assert_eq!(worker.phase_reason(0), Some("user_invalidated"));
    worker
        .config
        .set(CaptureConfigPatch {
            paused: Some(true),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    worker.cycle_at(start + Duration::from_millis(100), 100);
    assert_eq!(worker.phase_reason(100), Some("paused"));
    worker
        .config
        .set(CaptureConfigPatch {
            paused: Some(false),
            ..CaptureConfigPatch::default()
        })
        .unwrap();
    assert!(worker
        .config
        .set(CaptureConfigPatch {
            crop: Some(CropOffsets {
                dx: -200,
                ..CropOffsets::default()
            }),
            ..CaptureConfigPatch::default()
        })
        .is_err());
    worker.cycle_at(start + Duration::from_millis(200), 200);
    assert_eq!(worker.phase_reason(200), Some("user_invalidated"));
    assert!(worker.source.grabbed_rects.is_empty());
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[test]
fn fix2_open_errors_have_distinct_reasons_and_recover_after_backoff() {
    let _gate = lock(&STATUS_TEST_GATE);
    for (error, reason) in [
        (OpenError::NoGameWindow, "no_game_window"),
        (
            OpenError::Unsupported("2560x1440".to_owned()),
            "capture_unavailable",
        ),
    ] {
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        worker.source.close();
        worker.source_open = false;
        worker.source.open_error = Some(error);
        worker.cycle_at(start, 0);
        assert_eq!(worker.phase(0), "unsupported");
        assert_eq!(worker.phase_reason(0), Some(reason));
        let generation = worker.controller.as_ref().unwrap().generation().unwrap();
        worker.source.open_error = None;
        fix2_assert_revalidated(&mut worker, start, 600, generation);
    }
}

#[test]
fn fix2_retry_keeps_capture_disabled() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    worker.capture_enabled = false;
    worker.config.invalidate_user();
    worker.config.retry();
    worker.cycle_at(start, 0);
    assert_eq!(worker.phase(0), "unsupported");
    assert_eq!(worker.phase_reason(0), Some("capture_disabled"));
    assert!(worker.source.grabbed_rects.is_empty());
}

#[test]
fn fix2_profile_name_selects_inner_or_framed_checks() {
    let _gate = lock(&STATUS_TEST_GATE);
    for (name, mode) in [
        ("p1080-default-v2", StructuralMode::Inner),
        ("p1080-default-v3", StructuralMode::Framed),
        ("future-framed", StructuralMode::Framed),
    ] {
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        worker.source.profile.as_mut().unwrap().1 = name.to_owned();
        let rect = worker.source.profile.as_ref().unwrap().0;
        worker.source.queue_sized_frame(rect.width, rect.height, 1);
        worker.cycle_at(start, 0);
        assert_eq!(worker.analyzer.structural_modes, [mode]);
    }
}

#[test]
fn user_moved_crop_on_v3_uses_inner_validation_and_the_default_uses_framed() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    assert_eq!(worker.structural_mode(), StructuralMode::Framed);
    worker.active_crop = CropOffsets {
        dx: 4,
        ..CropOffsets::default()
    };
    assert_eq!(worker.structural_mode(), StructuralMode::Inner);
    worker.active_crop = CropOffsets::default();
    worker.profile_name = Some(INNER_PROFILE_NAME.to_owned());
    assert_eq!(worker.structural_mode(), StructuralMode::Inner);
}

#[test]
fn fix2_inner_crop_goes_live_even_when_full_analyze_reports_no_frame() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut fake = fix2_worker(start);
    // The Inner structural mode belongs to the v2 (inner-map) profile.
    fake.source.profile.as_mut().unwrap().1 = INNER_PROFILE_NAME.to_owned();
    let services = WorkerServices {
        analyzer: MinimapAnalyzer,
        risk: fake.risk,
        events: fake.events,
        header_codec: fake.header_codec,
        gsi: fake.gsi,
        resources: fake.resources,
        capture_enabled: true,
        config: fake.config,
        proposer: fake.proposer,
    };
    let mut worker = CaptureHostWorker::<_, CaptureControllerAccess, _, _, _, _>::new(
        fake.source,
        services,
        start,
    );
    let side = DEFAULT_PROFILE_SIDE;
    let mut pixels = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let value = if x < 3 || y < 3 || x >= side - 3 || y >= side - 3 {
                180
            } else if (x + y) % 2 == 0 {
                60
            } else {
                100
            };
            pixels.extend_from_slice(&[value, value, value, 255]);
        }
    }
    assert!(!kohbor_minimap_cv::analyze(&pixels, side, side, side * 4, Team::Dire).structural_ok);
    for index in 0..30_u64 {
        worker.source.grabs.push_back((
            Grab::Frame {
                width: side,
                height: side,
                stride: side * 4,
                acquired_us: index * 1000,
            },
            pixels.clone(),
        ));
        worker.cycle_at(start + Duration::from_millis(index * 34), index * 34);
        if index < 29 {
            assert_ne!(worker.phase(index * 34), "live");
        }
    }
    let gsi = worker.gsi.read();
    worker.analysis_tick(1000, Some(&gsi));
    assert_eq!(worker.phase(1000), "live");
    assert!(worker.latest_admitted.read().is_some());
}

#[test]
fn fix2_pending_invalidation_blocks_status_and_frames_before_the_next_cycle() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    fix2_assert_revalidated(&mut worker, start, 0, 0);
    let generation = worker.controller.as_ref().unwrap().generation().unwrap();
    worker.config.invalidate_user();
    let mut sinks = vec![FakeFrameSink::default()];
    worker.publish_frame_to(start + Duration::from_millis(1100), 1100, &mut sinks);
    assert!(sinks[0].messages.is_empty());
    worker.publish_status(start + Duration::from_millis(1100), 1100);
    let status = lock(&worker.events.0).last().unwrap().1.clone();
    assert_eq!(status["phase_reason"], "user_invalidated");
    assert_eq!(status["phase"], "unsupported");
    // Even an invalidate/retry pair arriving between cycles must fence the old frame.
    worker.config.retry();
    fix2_assert_revalidated(&mut worker, start, 1200, generation);
}

#[test]
fn fix2r2_admitted_inner_rings_reach_risk_as_a_known_count() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut fake = fix2_worker(start);
    // The Inner structural mode belongs to the v2 (inner-map) profile.
    fake.source.profile.as_mut().unwrap().1 = INNER_PROFILE_NAME.to_owned();
    // The drawn ring sizes assume the 260 px inner-map geometry of the v2 profile.
    fake.source.profile.as_mut().unwrap().0 = Rect {
        x: 10,
        y: 811,
        width: 260,
        height: 260,
    };
    let services = WorkerServices {
        analyzer: MinimapAnalyzer,
        risk: fake.risk,
        events: fake.events,
        header_codec: fake.header_codec,
        gsi: fake.gsi,
        resources: fake.resources,
        capture_enabled: true,
        config: fake.config,
        proposer: fake.proposer,
    };
    let mut worker = CaptureHostWorker::<_, CaptureControllerAccess, _, _, _, _>::new(
        fake.source,
        services,
        start,
    );
    let side = 260_u32;
    let mut pixels = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let color = if x < 3 || y < 3 || x >= side - 3 || y >= side - 3 {
                [50, 90, 40, 255]
            } else if (x / 32 + y / 32) % 2 == 0 {
                [18, 24, 14, 255]
            } else {
                [35, 44, 29, 255]
            };
            pixels.extend_from_slice(&color);
        }
    }
    for (cx, cy) in [(50_i32, 50_i32), (110, 150)] {
        for dy in -9_i32..=9 {
            for dx in -9_i32..=9 {
                if (25..=81).contains(&(dx * dx + dy * dy)) {
                    let offset = (((cy + dy) as u32 * side + (cx + dx) as u32) * 4) as usize;
                    pixels[offset..offset + 4].copy_from_slice(&[41, 41, 219, 255]);
                }
            }
        }
    }
    let report = kohbor_minimap_cv::analyze(&pixels, side, side, side * 4, Team::Dire);
    assert!(!report.structural_ok);
    assert_eq!(report.enemy_blobs.len(), 2);
    for index in 0..30_u64 {
        worker.source.grabs.push_back((
            Grab::Frame {
                width: side,
                height: side,
                stride: side * 4,
                acquired_us: index * 1000,
            },
            pixels.clone(),
        ));
        worker.cycle_at(start + Duration::from_millis(index * 34), index * 34);
    }
    let gsi = worker.gsi.read();
    worker.analysis_tick(1000, Some(&gsi));
    assert_eq!(worker.phase(1000), "live");
    assert_eq!(lock(&worker.risk.seen_visible).last(), Some(&Some(2)));
}

#[test]
fn fix2r2_commands_during_grab_drop_pixels_and_require_revalidation() {
    let _gate = lock(&STATUS_TEST_GATE);
    for action in [
        "invalidate_retry",
        "retry",
        "same_crop",
        "reset",
        "confirm",
        "accept",
    ] {
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        fix2_assert_revalidated(&mut worker, start, 0, 0);
        let generation = worker.controller.as_ref().unwrap().generation().unwrap();
        let config = worker.config.clone();
        worker.source.after_grab = Some(Arc::new(move || match action {
            "invalidate_retry" => {
                config.invalidate_user();
                config.retry();
            }
            "retry" => {
                config.retry();
            }
            "same_crop" => {
                config
                    .set(CaptureConfigPatch {
                        crop: Some(CropOffsets::default()),
                        ..CaptureConfigPatch::default()
                    })
                    .unwrap();
            }
            "reset" => {
                config.reset_crop().unwrap();
            }
            "confirm" => {
                config.confirm_crop().unwrap();
            }
            "accept" => {
                config.set_proposal(
                    config.get().profile_rect.map(Into::into),
                    ProposalStatus::Found,
                );
                config.accept_proposal().unwrap();
            }
            _ => unreachable!(),
        }));
        worker
            .source
            .queue_sized_frame(DEFAULT_PROFILE_SIDE, DEFAULT_PROFILE_SIDE, 200);
        worker.cycle_at(start + Duration::from_millis(1100), 1100);
        let mut sinks = vec![FakeFrameSink::default()];
        worker.publish_frame_to(start + Duration::from_millis(1100), 1100, &mut sinks);
        assert!(
            worker.latest_admitted.read().is_none(),
            "stale pixels admitted after {action}"
        );
        assert!(
            sinks[0].messages.is_empty(),
            "stale pixels published after {action}"
        );
        fix2_assert_revalidated(&mut worker, start, 1200, generation);
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }
}

#[test]
fn fix2r2_invalidate_during_grab_drops_old_and_new_pixels() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    fix2_assert_revalidated(&mut worker, start, 0, 0);
    let config = worker.config.clone();
    worker.source.after_grab = Some(Arc::new(move || config.invalidate_user()));
    worker
        .source
        .queue_sized_frame(DEFAULT_PROFILE_SIDE, DEFAULT_PROFILE_SIDE, 200);
    worker.cycle_at(start + Duration::from_millis(1100), 1100);
    assert!(worker.latest_admitted.read().is_none());
    assert_eq!(worker.phase_reason(1100), Some("user_invalidated"));
}

#[test]
fn fix2r2_retry_between_admit_and_publish_suppresses_old_frame() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    fix2_assert_revalidated(&mut worker, start, 0, 0);
    worker
        .source
        .queue_sized_frame(DEFAULT_PROFILE_SIDE, DEFAULT_PROFILE_SIDE, 200);
    worker.capture_one(start + Duration::from_millis(1100), 1100, None);
    worker.config.retry();
    let mut sinks = vec![FakeFrameSink::default()];
    worker.publish_frame_to(start + Duration::from_millis(1101), 1101, &mut sinks);
    assert!(sinks[0].messages.is_empty());
}

#[test]
fn fix2r2_deferred_invalidation_does_not_reassert_after_retry() {
    let _gate = lock(&STATUS_TEST_GATE);
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    worker.config.invalidate_user();
    worker.config.retry();
    // Model the worker consuming an earlier invalidation after the retry command.
    worker.invalidate_for_user(0);
    assert_ne!(worker.phase_reason(0), Some("user_invalidated"));
    fix2_assert_revalidated(&mut worker, start, 100, 0);
}

#[test]
fn fix2r2_legacy_or_other_profile_keeps_fps_but_resets_crop_without_rewriting() {
    for profile in [None, Some("p1080-default-v1"), Some("future-other-profile")] {
        let dir = test_config_dir("profile-migration");
        std::fs::create_dir_all(&dir).unwrap();
        let mut saved = json!({"schema_version": 1, "crop": {"dx": 3, "dy": -1, "dw": -2, "dh": -2}, "display_fps": 15, "crop_confirmed": true});
        if let Some(profile) = profile {
            saved["profile"] = json!(profile);
        }
        let bytes = serde_json::to_vec(&saved).unwrap();
        let path = dir.join(CAPTURE_CONFIG_FILE);
        std::fs::write(&path, &bytes).unwrap();
        let store = CaptureConfigStore::open(dir.clone());
        assert_eq!(store.get().display_fps, 15, "{profile:?}");
        assert_eq!(store.get().crop, CropOffsets::default(), "{profile:?}");
        assert!(!store.get().crop_confirmed);
        store.retry();
        store.set(CaptureConfigPatch::default()).unwrap();
        store
            .set(CaptureConfigPatch {
                crop: Some(CropOffsets::default()),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        store
            .set(CaptureConfigPatch {
                display_fps: Some(30),
                ..CaptureConfigPatch::default()
            })
            .unwrap();
        let rewritten: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(rewritten["profile"], "p1080-default-v3");
        assert_eq!(rewritten["schema_version"], 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn fix2r2_matching_profile_round_trip_keeps_crop_and_confirmation() {
    let dir = test_config_dir("profile-round-trip");
    let store = CaptureConfigStore::open(dir.clone());
    let crop = CropOffsets {
        dx: 3,
        dy: -1,
        dw: -2,
        dh: -2,
    };
    store
        .set(CaptureConfigPatch {
            crop: Some(crop),
            display_fps: Some(15),
            paused: None,
        })
        .unwrap();
    store.confirm_crop().unwrap();
    let bytes = std::fs::read(dir.join(CAPTURE_CONFIG_FILE)).unwrap();
    let saved: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(saved["profile"], "p1080-default-v3");
    let loaded = CaptureConfigStore::open(dir.clone()).get();
    assert_eq!(loaded.crop, crop);
    assert!(loaded.crop_confirmed);
    assert_eq!(loaded.display_fps, 15);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn fix2r2_native_unsupported_reports_unavailable_with_detail_and_recovers() {
    let _gate = lock(&STATUS_TEST_GATE);
    for message in [
        "DXGI format is not BGRA",
        "duplication API unavailable",
        "2560x1440 unsupported",
    ] {
        let start = Instant::now();
        let mut worker = fix2_worker(start);
        worker.source.close();
        worker.source_open = false;
        worker.source.open_error = Some(OpenError::Unsupported(message.to_owned()));
        worker.cycle_at(start, 0);
        worker.publish_status(start, 0);
        let status = lock(&worker.events.0).last().unwrap().1.clone();
        assert_eq!(status["phase"], "unsupported");
        assert_eq!(status["phase_reason"], "capture_unavailable");
        assert_eq!(status["phase_detail"], message);
        let generation = worker.controller.as_ref().unwrap().generation().unwrap();
        worker.source.open_error = None;
        fix2_assert_revalidated(&mut worker, start, 600, generation);
        worker.publish_status(start + Duration::from_millis(1600), 1600);
        assert!(lock(&worker.events.0).last().unwrap().1["phase_detail"].is_null());
    }
}

#[test]
fn fix2r2_resolution_reason_requires_observed_geometry_and_detail_is_nullable() {
    let _gate = lock(&STATUS_TEST_GATE);
    let unknown = unknown_capture_status();
    assert!(unknown.as_object().unwrap().contains_key("phase_detail"));
    assert!(unknown["phase_detail"].is_null());
    let start = Instant::now();
    let mut worker = fix2_worker(start);
    worker.source.output.as_mut().unwrap().width = 2560;
    worker.source.output.as_mut().unwrap().height = 1440;
    worker.source.profile = None;
    worker.cycle_at(start, 0);
    worker.publish_status(start, 0);
    let status = lock(&worker.events.0).last().unwrap().1.clone();
    assert_eq!(status["phase_reason"], "unsupported_resolution");
    assert!(status.as_object().unwrap().contains_key("phase_detail"));
    assert!(status["phase_detail"].is_null());
}

#[test]
fn duration_window_max_covers_only_the_last_second() {
    let start = Instant::now();
    let mut window = DurationWindow::default();
    assert_eq!(window.max_ms(start), None);
    window.record(start, Duration::from_millis(40));
    window.record(start + Duration::from_millis(100), Duration::from_millis(3));
    assert_eq!(
        window.max_ms(start + Duration::from_millis(100)),
        Some(40.0)
    );
    // The 40 ms sample is older than one second here; only the 3 ms sample remains.
    assert_eq!(
        window.max_ms(start + Duration::from_millis(1050)),
        Some(3.0)
    );
    assert_eq!(window.max_ms(start + Duration::from_secs(3)), None);
}

#[test]
fn game_window_lookup_time_is_recorded_for_the_summary() {
    let start = Instant::now();
    let mut worker = worker_with_profile(
        start,
        Rect {
            x: 0,
            y: 800,
            width: 280,
            height: 280,
        },
    );
    // worker_with_profile already ran one profile refresh, which looks the window up once.
    let now = Instant::now();
    assert!(worker.lookup_duration.mean_ms(now).is_some());
    assert_eq!(worker.lookup_duration.samples.len(), 1);
    assert!(worker.cycle_duration.samples.is_empty());
    let _ = std::fs::remove_dir_all(&worker.config.data_dir);
}

#[cfg(feature = "lab")]
mod stage_diag_cases {
    use super::*;
    use stage_diag::{Attempt, AttemptOutcome, Blocked, RequestOutcome};

    const SIDE: u32 = 328;
    const BORDER: u32 = 3;

    fn put(pixels: &mut [u8], x: u32, y: u32, bgra: [u8; 4]) {
        let offset = ((y * SIDE + x) * 4) as usize;
        pixels[offset..offset + 4].copy_from_slice(&bgra);
    }

    fn paint(pixels: &mut [u8], r: (u32, u32, u32, u32), border: [u8; 4], texture: [u8; 2]) {
        let (rx, ry, rw, rh) = r;
        for y in ry..ry + rh {
            for x in rx..rx + rw {
                let on_border = x < rx + BORDER
                    || y < ry + BORDER
                    || x >= rx + rw - BORDER
                    || y >= ry + rh - BORDER;
                let pixel = if on_border {
                    border
                } else if ((x / 8) + (y / 8)) % 2 == 0 {
                    [texture[0], texture[0], texture[0], 255]
                } else {
                    [texture[1], texture[1], texture[1], 255]
                };
                put(pixels, x, y, pixel);
            }
        }
    }

    fn nested_frame() -> Vec<u8> {
        let mut pixels = [35, 55, 83, 255].repeat((SIDE * SIDE) as usize);
        paint(&mut pixels, (0, 48, 280, 280), [80, 80, 80, 255], [22, 48]);
        paint(&mut pixels, (30, 108, 160, 160), [255; 4], [0, 100]);
        pixels
    }

    fn marginal_frame() -> Vec<u8> {
        let mut pixels = vec![0; (SIDE * SIDE * 4) as usize];
        for y in 0..SIDE {
            for x in 0..SIDE {
                let noise =
                    ((x.wrapping_mul(37) ^ y.wrapping_mul(71) ^ x.wrapping_mul(y)) % 29) as u8;
                put(&mut pixels, x, y, [35 + noise, 55 + noise, 83 + noise, 255]);
            }
        }
        paint(
            &mut pixels,
            (0, 48, 280, 280),
            [170, 170, 170, 255],
            [22, 48],
        );
        pixels
    }

    fn uniform_frame() -> Vec<u8> {
        [35, 55, 83, 255].repeat((SIDE * SIDE) as usize)
    }

    fn frame(pixels: Vec<u8>) -> (Grab, Vec<u8>) {
        (
            Grab::Frame {
                width: SIDE,
                height: SIDE,
                stride: SIDE * 4,
                acquired_us: 1000,
            },
            pixels,
        )
    }

    struct Outcome {
        status: ProposalStatus,
        proposal: Option<ScreenRect>,
        crop_unchanged: bool,
        report: Option<stage_diag::Report>,
        grab_total: u64,
    }

    fn search(grabs: Vec<(Grab, Vec<u8>)>, armed: bool, occluded: bool) -> Outcome {
        let start = Instant::now();
        let profile = Rect {
            x: 0,
            y: 800,
            width: 280,
            height: 280,
        };
        let mut worker = worker_with_profile(start, profile);
        let crop_before = worker.config.get().crop;
        if armed {
            worker.arm_stage_diagnostic(Instant::now());
        }
        worker.config.request_proposal();
        worker.start_proposal_if_requested();
        worker.proposer = Box::new(CvFrameProposer);
        if occluded {
            worker.occlusion = Some(true);
        }
        for grab in grabs {
            worker.source.grabs.push_back(grab);
        }
        for sequence in 1..=CROP_SEARCH_MAX_FRAMES {
            worker.capture_proposal_frame(
                start + Duration::from_millis(u64::from(sequence) * 10),
                u64::from(sequence) * 10,
            );
        }
        let config = worker.config.get();
        let outcome = Outcome {
            status: config.proposal_status,
            proposal: config.proposal,
            crop_unchanged: config.crop == crop_before,
            report: worker.stage_report().cloned(),
            grab_total: worker.grab_total,
        };
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
        outcome
    }

    fn five(make: impl Fn() -> (Grab, Vec<u8>)) -> Vec<(Grab, Vec<u8>)> {
        (0..CROP_SEARCH_MAX_FRAMES).map(|_| make()).collect()
    }

    #[test]
    fn observer_on_and_off_give_the_same_proposal_and_keep_the_crop() {
        for make in [
            nested_frame as fn() -> Vec<u8>,
            marginal_frame,
            uniform_frame,
        ] {
            let off = search(five(|| frame(make())), false, false);
            let on = search(five(|| frame(make())), true, false);
            assert_eq!(off.status, on.status);
            assert_eq!(off.proposal, on.proposal);
            assert_eq!(off.grab_total, on.grab_total);
            assert!(off.crop_unchanged && on.crop_unchanged);
            assert!(off.report.is_none(), "unarmed search must record nothing");
            assert!(on.report.is_some());
        }
    }

    #[test]
    fn strong_inner_frame_is_found_and_every_attempt_is_a_candidate() {
        let outcome = search(five(|| frame(nested_frame())), true, false);
        assert_eq!(outcome.status, ProposalStatus::Found);
        let report = outcome.report.expect("report");
        assert_eq!(report.request, Some(RequestOutcome::Started));
        assert_eq!(report.output, Some((1920, 1080)));
        assert_eq!(report.search, Some((0, 752, 328, 328)));
        assert!(report.finished && report.found);
        assert_eq!(report.attempts.len(), 5);
        for Attempt { outcome, cv } in &report.attempts {
            assert_eq!(*outcome, AttemptOutcome::Candidate);
            assert_eq!(cv.expect("trace").max_score_milli, 1000);
        }
    }

    #[test]
    fn marginal_frame_is_not_found_at_the_confidence_filter() {
        let outcome = search(five(|| frame(marginal_frame())), true, false);
        assert_eq!(outcome.status, ProposalStatus::NotFound);
        assert!(outcome.crop_unchanged);
        let report = outcome.report.expect("report");
        assert!(report.finished && !report.found);
        assert_eq!(report.attempts.len(), 5);
        for attempt in &report.attempts {
            assert_eq!(
                attempt.outcome,
                AttemptOutcome::Cv(kohbor_minimap_cv::CvTerminal::ConfidenceNotAboveMinimum)
            );
            assert_eq!(attempt.cv.expect("trace").max_score_milli, 379);
        }
    }

    #[test]
    fn uniform_frame_is_not_found_before_any_scoring() {
        let outcome = search(five(|| frame(uniform_frame())), true, false);
        let report = outcome.report.expect("report");
        assert!(report
            .attempts
            .iter()
            .all(|a| a.outcome == AttemptOutcome::Cv(kohbor_minimap_cv::CvTerminal::NoEdges)));
    }

    #[test]
    fn wrong_shape_timeout_and_access_loss_are_distinct_outcomes() {
        let shaped = five(|| {
            (
                Grab::Frame {
                    width: 100,
                    height: 100,
                    stride: 400,
                    acquired_us: 1000,
                },
                vec![0; 400 * 100],
            )
        });
        let report = search(shaped, true, false).report.expect("report");
        assert!(report
            .attempts
            .iter()
            .all(|a| a.outcome == AttemptOutcome::FrameShapeMismatch));

        let timeouts = five(|| (Grab::Timeout, Vec::new()));
        let report = search(timeouts, true, false).report.expect("report");
        assert!(report
            .attempts
            .iter()
            .all(|a| a.outcome == AttemptOutcome::Timeout));
        assert!(report.finished && !report.found);

        let lost = vec![(Grab::AccessLost, Vec::new())];
        let outcome = search(lost, true, false);
        let report = outcome.report.expect("report");
        assert_eq!(report.attempts.len(), 1);
        assert_eq!(report.attempts[0].outcome, AttemptOutcome::AccessLost);
        assert!(report.finished && !report.found);
        assert_eq!(outcome.status, ProposalStatus::NotFound);
    }

    #[test]
    fn occlusion_is_a_block_not_an_attempt() {
        let outcome = search(five(|| frame(nested_frame())), true, true);
        let report = outcome.report.expect("report");
        assert!(report.attempts.is_empty());
        assert_eq!(report.last_blocked, Some(Blocked::Occluded));
        assert!(
            !report.finished,
            "a blocked search has not reached a terminal outcome"
        );
        assert!(outcome.crop_unchanged);
    }

    #[test]
    fn request_level_failures_and_expired_arms_are_recorded_or_ignored() {
        let start = Instant::now();
        // No profile: ends immediately with zero attempts.
        let mut worker = fake_worker(FakeFrameSource::supported(), true, start, events());
        worker.arm_stage_diagnostic(Instant::now());
        worker.config.request_proposal();
        worker.start_proposal_if_requested();
        let report = worker.stage_report().cloned().expect("report");
        assert_eq!(report.request, Some(RequestOutcome::NoProfile));
        assert!(report.finished && report.attempts.is_empty());
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);

        // An arm older than the TTL does not observe the request.
        let mut worker = worker_with_profile(
            start,
            Rect {
                x: 0,
                y: 800,
                width: 280,
                height: 280,
            },
        );
        if let Some(old) =
            Instant::now().checked_sub(Duration::from_secs(stage_diag::ARM_TTL_SECS + 1))
        {
            worker.arm_stage_diagnostic(old);
            worker.config.request_proposal();
            worker.start_proposal_if_requested();
            assert!(worker.stage_report().is_none());
        }
        let _ = std::fs::remove_dir_all(&worker.config.data_dir);
    }
}

// ---- Presence-only vision path (DATA-005, VISION-002, ALERT-006) through the real RiskEngine ----
// The host feeds anonymous blob counts (no track key, no identity) into kohbor-risk. These tests drive
// analysis_tick end to end with a scripted analyzer, so the host gating and the engine rules are
// checked together. Synthetic evidence only.

/// Returns a fixed sequence of anonymous blob counts, one per analysis call; repeats the last.
#[derive(Default)]
struct ScriptedCounts {
    counts: VecDeque<usize>,
    last: usize,
}

impl FrameAnalyzer for ScriptedCounts {
    fn structural_check(
        &mut self,
        _bgra: &[u8],
        _width: u32,
        _height: u32,
        _stride: u32,
        _mode: StructuralMode,
    ) -> bool {
        true
    }

    fn analyze(
        &mut self,
        _bgra: &[u8],
        _width: u32,
        _height: u32,
        _stride: u32,
        _enemy: Option<Team>,
    ) -> PixelReport {
        if let Some(next) = self.counts.pop_front() {
            self.last = next;
        }
        PixelReport {
            structural_ok: true,
            enemy_blobs: (0..self.last)
                .map(|index| Blob {
                    x_milli: 100 + 150 * index as u16,
                    y_milli: 700,
                    area: 6,
                })
                .collect(),
        }
    }
}

type PresenceWorker = CaptureHostWorker<
    FakeFrameSource,
    FakeCaptureAccess,
    ScriptedCounts,
    RiskEngine,
    FakeEvents,
    MvpFrameHeaderCodec,
>;

type Emitted = Arc<Mutex<Vec<(String, Value)>>>;

fn presence_worker(counts: impl IntoIterator<Item = usize>) -> (PresenceWorker, Emitted) {
    let emitted: Emitted = Arc::new(Mutex::new(Vec::new()));
    let mut worker = CaptureHostWorker::new(
        FakeFrameSource::supported(),
        WorkerServices {
            analyzer: ScriptedCounts {
                counts: counts.into_iter().collect(),
                last: 0,
            },
            risk: RiskEngine::new(),
            events: FakeEvents(Arc::clone(&emitted)),
            header_codec: MvpFrameHeaderCodec,
            gsi: GsiView::new(GsiSnapshot::default),
            resources: ResourceView::new(ResourceSample::default),
            capture_enabled: true,
            config: Arc::new(CaptureConfigStore::open(test_config_dir("presence"))),
            proposer: Box::new(FakeFrameProposer::default()),
        },
        Instant::now(),
    );
    worker.game_phase = Some(GamePhase::Live);
    let mut controller = FakeCaptureAccess::unvalidated(7);
    controller.validated = true;
    worker.controller = Some(controller);
    (worker, emitted)
}

fn in_match_gsi() -> GsiSnapshot {
    GsiSnapshot {
        team: Some("radiant".to_owned()),
        alive: Some(true),
        hp_pct: Some(100),
        in_match: true,
        game_phase: Some(GamePhase::Live),
        age_ms: Some(0),
        ..GsiSnapshot::default()
    }
}

/// One analysis tick with a healthy admitted frame acquired at `now_ms`.
fn covered_tick(worker: &mut PresenceWorker, sequence: u64, now_ms: u64, gsi: &GsiSnapshot) {
    worker.controller.as_mut().unwrap().last_healthy_ms = Some(now_ms);
    worker
        .latest_admitted
        .replace(admitted_pixels(sequence, now_ms));
    worker.analysis_tick(now_ms, Some(gsi));
}

fn risk_payloads(emitted: &Emitted) -> Vec<Value> {
    lock(emitted)
        .iter()
        .filter(|(event, _)| event == "risk://state")
        .map(|(_, value)| value.clone())
        .collect()
}

fn has_event(payload: &Value, name: &str) -> bool {
    payload["events"]
        .as_array()
        .is_some_and(|events| events.iter().any(|event| event == name))
}

#[test]
fn dec_risk_detail_anonymous_group_drop_is_never_an_admitted_alert() {
    // Five enemies seen, then three vanish together and stay gone: the anonymous rule may raise
    // its experimental alert, but with no certified identity the gate-B admission never admits,
    // so the UI-008 frame has nothing critical to show.
    let gsi = in_match_gsi();
    let counts = std::iter::repeat_n(5, 60).chain(std::iter::repeat_n(2, 400));
    let (mut worker, emitted) = presence_worker(counts);
    for (index, now_ms) in (0..=40_000_u64).step_by(100).enumerate() {
        covered_tick(&mut worker, index as u64 + 1, now_ms, &gsi);
    }
    let all = risk_payloads(&emitted);
    assert!(!all.is_empty());
    for payload in &all {
        assert_eq!(payload["admitted_alert"], false, "{payload}");
    }
}

#[test]
fn vision_002_coverage_loss_after_presence_manufactures_no_missing_and_no_all_clear() {
    let gsi = in_match_gsi();
    let (mut worker, emitted) = presence_worker([3; 11]);
    for (index, now_ms) in (0..=1_000_u64).step_by(100).enumerate() {
        covered_tick(&mut worker, index as u64 + 1, now_ms, &gsi);
    }
    let seen = risk_payloads(&emitted);
    assert_eq!(seen.last().unwrap()["visible"], 3, "enemies were observed");
    let before_loss = seen.len();

    // The camera stops yielding valid frames: no new admitted frame and no healthy cycle. The last
    // frame stays valid coverage for its 2000 ms freshness window, then coverage turns stale and,
    // after 5000 ms, unavailable.
    for now_ms in (1_100..=3_000_u64).step_by(100) {
        worker.analysis_tick(now_ms, Some(&gsi));
    }
    let fresh_window = risk_payloads(&emitted).len();
    for now_ms in (3_100..=8_000_u64).step_by(100) {
        worker.analysis_tick(now_ms, Some(&gsi));
    }
    let all = risk_payloads(&emitted);
    assert!(
        !all[before_loss..]
            .iter()
            .any(|payload| has_event(payload, "enemy_missing")),
        "no missing episode from absent frames"
    );
    let after = &all[fresh_window..];
    assert!(!after.is_empty(), "the coverage change is published");
    for payload in after {
        assert_eq!(
            payload["visible"],
            Value::Null,
            "no count, and never 0: {payload}"
        );
        assert_eq!(payload["baseline"], Value::Null, "{payload}");
        assert_eq!(payload["vision_source"], false, "{payload}");
    }
    assert!(
        after
            .iter()
            .any(|payload| has_event(payload, "risk_unavailable")),
        "coverage becomes unavailable rather than safe"
    );
}

#[test]
fn alert_006_missing_notice_is_strictly_after_5000ms_of_covered_absence_and_once_per_episode() {
    // Five covered counts of 3 build the baseline; from t=500 one enemy leaves the map. The median
    // reaches 2 at t=700, so the absence episode starts there.
    let gsi = in_match_gsi();
    let counts = std::iter::repeat_n(3, 5).chain(std::iter::repeat_n(2, 200));
    let (mut worker, emitted) = presence_worker(counts);
    let mut sequence = 0_u64;
    for now_ms in (0..=5_700_u64).step_by(100) {
        sequence += 1;
        covered_tick(&mut worker, sequence, now_ms, &gsi);
    }
    let at_5000 = risk_payloads(&emitted);
    assert!(
        !at_5000
            .iter()
            .any(|payload| has_event(payload, "enemy_missing")),
        "no threshold event at exactly 5000 ms of absence"
    );
    let mark = at_5000.len();

    sequence += 1;
    covered_tick(&mut worker, sequence, 5_701, &gsi);
    let all = risk_payloads(&emitted);
    assert!(
        all[mark..]
            .iter()
            .any(|payload| has_event(payload, "enemy_missing")),
        "an eligible event after 5000 ms"
    );

    for now_ms in (5_800..=12_000_u64).step_by(100) {
        sequence += 1;
        covered_tick(&mut worker, sequence, now_ms, &gsi);
    }
    let total = risk_payloads(&emitted)
        .iter()
        .filter(|payload| has_event(payload, "enemy_missing"))
        .count();
    assert_eq!(total, 1, "once per absence episode");
}

/// Drives a scripted anonymous-count scenario (`plan` is `(ticks, count)` runs at 100 ms per
/// tick; the last count repeats) and returns what the test-only audible cue was offered, the
/// number of `enemy_missing` notices and the number of `risk_alert` events on `risk://state`.
fn run_group_scenario(
    plan: &[(usize, usize)],
    gsi: &GsiSnapshot,
    until_ms: u64,
) -> (Vec<crate::risk_test_cue::GroupMissingNotice>, usize, usize) {
    let mut counts: Vec<usize> = plan
        .iter()
        .flat_map(|&(ticks, count)| std::iter::repeat_n(count, ticks))
        .collect();
    counts.extend(std::iter::repeat_n(plan.last().map_or(0, |run| run.1), 600));
    let (mut worker, emitted) = presence_worker(counts);
    crate::risk_test_cue::take_offered_for_test();
    for (index, now_ms) in (0..=until_ms).step_by(100).enumerate() {
        covered_tick(&mut worker, index as u64 + 1, now_ms, gsi);
    }
    let payloads = risk_payloads(&emitted);
    let count = |name: &str| {
        payloads
            .iter()
            .filter(|payload| has_event(payload, name))
            .count()
    };
    (
        crate::risk_test_cue::take_offered_for_test(),
        count("enemy_missing"),
        count("risk_alert"),
    )
}

/// Baseline 3, two enemies leave together and stay away.
fn run_group_missing_scenario(
    gsi: &GsiSnapshot,
    until_ms: u64,
) -> Vec<crate::risk_test_cue::GroupMissingNotice> {
    run_group_scenario(&[(5, 3), (400, 1)], gsi, until_ms).0
}

#[test]
fn test_cue_is_never_offered_for_a_single_missing_enemy() {
    let mut gsi = in_match_gsi();
    gsi.game_clock_s = Some(612);
    let (offered, notices, alerts) = run_group_scenario(&[(5, 3), (600, 2)], &gsi, 60_000);
    assert_eq!(
        notices, 1,
        "ALERT-006 notice behaviour on risk://state is unchanged"
    );
    assert_eq!(alerts, 0, "one missing enemy is never a group alert");
    assert!(
        offered.is_empty(),
        "no sound for one missing enemy: {offered:?}"
    );
}

#[test]
fn test_cue_is_offered_once_for_two_enemies_missing_together_and_never_before() {
    let mut gsi = in_match_gsi();
    gsi.game_clock_s = Some(612);
    let before = run_group_missing_scenario(&gsi, 5_500);
    assert!(
        before.is_empty(),
        "no sound at or before 5000 ms of a coordinated drop: {before:?}"
    );

    let offered = run_group_missing_scenario(&gsi, 25_000);
    assert_eq!(
        offered,
        vec![crate::risk_test_cue::GroupMissingNotice {
            game_clock_s: Some(612),
            visible: Some(1),
            baseline: Some(3),
        }],
        "one cue per group drop, with counts and clock only"
    );

    let (offered, _, alerts) = run_group_scenario(&[(5, 4), (400, 2)], &gsi, 25_000);
    assert_eq!(alerts, 1);
    assert_eq!(offered.len(), 1, "baseline 4, two leave: {offered:?}");
    assert_eq!(
        (offered[0].visible, offered[0].baseline),
        (Some(2), Some(4))
    );

    // Two enemies leave one after the other, still inside the 3 s window: one cue.
    let (offered, _, alerts) = run_group_scenario(&[(5, 3), (15, 2), (400, 1)], &gsi, 25_000);
    assert_eq!(
        (alerts, offered.len()),
        (1, 1),
        "staggered inside 3 s: {offered:?}"
    );
}

#[test]
fn test_cue_is_not_offered_when_the_count_recovers_before_five_seconds() {
    let gsi = in_match_gsi();
    // Two leave at 0.5 s and the count is back at 3 s later (well under the 5 s hold).
    let (offered, _, alerts) = run_group_scenario(&[(5, 3), (40, 1), (600, 3)], &gsi, 30_000);
    assert_eq!(alerts, 0);
    assert!(offered.is_empty(), "{offered:?}");
}

#[test]
fn test_cue_respects_the_thirty_second_alert_cooldown() {
    let gsi = in_match_gsi();
    // Group drop at 0.5 s (cue near 5.6 s), full recovery at 7 s, second group drop at 10 s.
    let plan = [(5, 3), (65, 1), (30, 3), (600, 1)];
    let (offered, _, alerts) = run_group_scenario(&plan, &gsi, 30_000);
    assert_eq!(
        alerts, 1,
        "second drop inside the 30 s cooldown raises no second alert"
    );
    assert_eq!(offered.len(), 1, "{offered:?}");
}

#[test]
fn test_cue_is_never_offered_for_unknown_stale_or_non_live_data() {
    let stale = GsiSnapshot {
        age_ms: Some(kohbor_risk::rules::GSI_STALE_MS + 1),
        ..in_match_gsi()
    };
    let unknown_age = GsiSnapshot {
        age_ms: None,
        ..in_match_gsi()
    };
    let not_in_match = GsiSnapshot {
        in_match: false,
        ..in_match_gsi()
    };
    let pregame = GsiSnapshot {
        game_phase: Some(GamePhase::Pregame),
        ..in_match_gsi()
    };
    let no_own_hero = GsiSnapshot {
        alive: None,
        ..in_match_gsi()
    };
    let post_game = GsiSnapshot {
        game_phase: Some(GamePhase::PostGame),
        ..in_match_gsi()
    };
    for (label, gsi) in [
        ("stale", stale),
        ("unknown age", unknown_age),
        ("not in match", not_in_match),
        ("pregame", pregame),
        ("no own hero (replay or spectate)", no_own_hero),
        ("post game", post_game),
    ] {
        let offered = run_group_missing_scenario(&gsi, 25_000);
        assert!(offered.is_empty(), "{label}: {offered:?}");
    }
}

#[test]
fn test_cue_guard_refuses_interrupted_coverage_and_a_missing_snapshot() {
    let output = |events: Vec<RiskEvent>| RiskOutput {
        meter: Meter::Unknown,
        gsi_source: true,
        vision_source: true,
        visible: Some(2),
        baseline: Some(3),
        events,
    };
    let gsi = in_match_gsi();
    let missing = output(vec![RiskEvent::RiskAlert]);
    assert!(group_missing_notice_for_test_cue(&missing, Coverage::Valid, Some(&gsi)).is_some());
    for coverage in [Coverage::Stale, Coverage::Unavailable] {
        assert!(group_missing_notice_for_test_cue(&missing, coverage, Some(&gsi)).is_none());
    }
    assert!(group_missing_notice_for_test_cue(&missing, Coverage::Valid, None).is_none());
    for other in [
        RiskEvent::EnemyMissing,
        RiskEvent::RiskRevision,
        RiskEvent::RiskUnavailable,
    ] {
        let quiet = output(vec![other]);
        assert!(
            group_missing_notice_for_test_cue(&quiet, Coverage::Valid, Some(&gsi)).is_none(),
            "only the count-based group risk_alert triggers the test cue (one missing enemy never does): {other:?}"
        );
    }
}

#[test]
fn data_005_risk_payload_carries_only_anonymous_counts_never_position_or_identity() {
    let gsi = in_match_gsi();
    let (mut worker, emitted) = presence_worker([2, 2, 2, 2, 2, 1, 1, 1]);
    for (index, now_ms) in (0..800_u64).step_by(100).enumerate() {
        covered_tick(&mut worker, index as u64 + 1, now_ms, &gsi);
    }
    let allowed = [
        "meter",
        "gsi_source",
        "vision_source",
        "sources",
        "visible",
        "baseline",
        "events",
        // DEC-RISK-DETAIL: a boolean admission state, no position or identity.
        "admitted_alert",
    ];
    let payloads = risk_payloads(&emitted);
    assert!(!payloads.is_empty());
    for payload in payloads {
        for key in payload.as_object().unwrap().keys() {
            assert!(allowed.contains(&key.as_str()), "unexpected field {key}");
        }
        let text = payload.to_string();
        for forbidden in [
            "x_milli", "y_milli", "hero", "track", "identity", "class", "hp",
        ] {
            assert!(!text.contains(forbidden), "{forbidden} in {text}");
        }
    }
}

#[test]
fn data_005_unknown_enemy_team_never_counts_sightings_even_with_blobs() {
    let gsi = GsiSnapshot {
        team: None,
        ..in_match_gsi()
    };
    let (mut worker, emitted) = presence_worker([4; 6]);
    for (index, now_ms) in (0..600_u64).step_by(100).enumerate() {
        covered_tick(&mut worker, index as u64 + 1, now_ms, &gsi);
    }
    let payloads = risk_payloads(&emitted);
    assert!(!payloads.is_empty());
    for payload in payloads {
        assert_eq!(payload["visible"], Value::Null, "{payload}");
        assert!(!has_event(&payload, "enemy_missing"));
    }
}

fn partial_roster_gate(team: &str) -> EnemyRosterGate<'_> {
    EnemyRosterGate {
        gsi_epoch: Some(9),
        memory_epoch: Some(9),
        live: true,
        in_match: true,
        fresh: true,
        team: Some(team),
    }
}

fn roster_with(heroes: &[(usize, &str)]) -> crate::draft_roster::SlotRoster {
    let mut roster = crate::draft_roster::SlotRoster::default();
    for (slot, hero) in heroes {
        roster.slots[*slot].hero.value = Some((*hero).to_owned());
    }
    roster
}

const DIRE_FIVE: [(usize, &str); 5] = [
    (5, "npc_dota_hero_axe"),
    (6, "npc_dota_hero_bane"),
    (7, "npc_dota_hero_chen"),
    (8, "npc_dota_hero_dazzle"),
    (9, "npc_dota_hero_enigma"),
];

/// Evidence class: synthetic. Five known enemies come back in roster (strip) order.
#[test]
fn enemy_roster_returns_five_known_enemies_in_strip_order() {
    let mut heroes = DIRE_FIVE.to_vec();
    heroes.push((0, "npc_dota_hero_bex"));
    let roster = roster_with(&heroes);
    let slots = enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots).unwrap();
    assert_eq!(
        slots,
        DIRE_FIVE
            .iter()
            .map(|(_, hero)| Some((*hero).to_owned()))
            .collect::<Vec<_>>()
    );
}

/// Evidence class: synthetic. One unread enemy keeps its column index as `None`.
#[test]
fn enemy_roster_keeps_an_unknown_slot_at_its_index() {
    let roster = roster_with(&[DIRE_FIVE[0], DIRE_FIVE[1], DIRE_FIVE[3], DIRE_FIVE[4]]);
    let slots = enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots).unwrap();
    assert_eq!(slots.len(), 5);
    assert_eq!(slots[0].as_deref(), Some("npc_dota_hero_axe"));
    assert_eq!(slots[1].as_deref(), Some("npc_dota_hero_bane"));
    assert_eq!(slots[2], None);
    assert_eq!(slots[3].as_deref(), Some("npc_dota_hero_dazzle"));
    assert_eq!(slots[4].as_deref(), Some("npc_dota_hero_enigma"));
    // A Dire player sees the Radiant slots 0-4 in the same order.
    let roster = roster_with(&[(1, "npc_dota_hero_axe"), (4, "npc_dota_hero_bane")]);
    let slots = enemy_roster_slots(partial_roster_gate("dire"), &roster.slots).unwrap();
    assert_eq!(
        slots,
        vec![
            None,
            Some("npc_dota_hero_axe".to_owned()),
            None,
            None,
            Some("npc_dota_hero_bane".to_owned())
        ]
    );
}

/// Evidence class: synthetic. No known enemy, a duplicate or a malformed id is not a roster.
#[test]
fn enemy_roster_rejects_none_known_and_duplicates() {
    let roster = roster_with(&[(0, "npc_dota_hero_bex")]);
    assert_eq!(
        enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots),
        Err("ROSTER_UNKNOWN")
    );
    let roster = roster_with(&[(5, "npc_dota_hero_axe"), (8, "npc_dota_hero_axe")]);
    assert_eq!(
        enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots),
        Err("ROSTER_UNKNOWN")
    );
    // A malformed id is treated as unknown, not as a hero.
    let roster = roster_with(&[(5, "axe"), (6, "npc_dota_hero_bane")]);
    let slots = enemy_roster_slots(partial_roster_gate("radiant"), &roster.slots).unwrap();
    assert_eq!(slots[0], None);
    assert_eq!(slots[1].as_deref(), Some("npc_dota_hero_bane"));
}

/// Evidence class: synthetic. Every session precondition still gates the roster.
#[test]
fn enemy_roster_keeps_every_session_precondition() {
    let roster = roster_with(&DIRE_FIVE);
    let base = partial_roster_gate("radiant");
    assert!(enemy_roster_slots(base, &roster.slots).is_ok());
    let failing = [
        EnemyRosterGate {
            memory_epoch: Some(8),
            ..base
        },
        EnemyRosterGate {
            memory_epoch: None,
            ..base
        },
        EnemyRosterGate {
            gsi_epoch: None,
            ..base
        },
        EnemyRosterGate {
            live: false,
            ..base
        },
        EnemyRosterGate {
            in_match: false,
            ..base
        },
        EnemyRosterGate {
            fresh: false,
            ..base
        },
        EnemyRosterGate { team: None, ..base },
        EnemyRosterGate {
            team: Some("spectator"),
            ..base
        },
    ];
    for gate in failing {
        assert_eq!(
            enemy_roster_slots(gate, &roster.slots),
            Err("ROSTER_UNKNOWN"),
            "{gate:?}"
        );
    }
}

/// Evidence class: synthetic. Roster-state counts and masks carry slot numbers only.
#[test]
fn roster_state_counts_sides_and_masks_unknown_and_abstained_slots() {
    let roster = roster_with(&[
        (0, "npc_dota_hero_bex"),
        (1, "npc_dota_hero_axe"),
        (5, "npc_dota_hero_bane"),
        (6, "npc_dota_hero_chen"),
        (7, "npc_dota_hero_dazzle"),
        (9, "npc_dota_hero_enigma"),
    ]);
    let mut readings: Vec<Option<crate::scoreboard_reader::ScoreboardHero>> = (0..10)
        .map(|_| {
            Some(crate::scoreboard_reader::ScoreboardHero {
                hero_id: "npc_dota_hero_x".to_owned(),
                confidence: 1.0,
            })
        })
        .collect();
    readings[8] = None;
    readings[3] = None;
    let state = RosterState::new(&roster.slots, &readings);
    assert_eq!(state.radiant_known, 2);
    assert_eq!(state.dire_known, 4);
    assert_eq!(
        state.unknown_mask,
        (1 << 2) | (1 << 3) | (1 << 4) | (1 << 8)
    );
    assert_eq!(state.abstained_mask, (1 << 3) | (1 << 8));
    assert_eq!(state.enemy_known("radiant"), Some(4));
    assert_eq!(state.enemy_known("dire"), Some(2));
    assert_eq!(state.enemy_known("spectator"), None);
}

/// Evidence class: synthetic. The roster-state line needs a confirmed panel, waits 5 s
/// between lines, stops at 120 per session and starts over for a new session.
#[test]
fn roster_state_log_is_rate_limited_per_session() {
    let start = Instant::now();
    let mut log = RosterStateLog::default();
    assert!(!log.admit(1, false, start));
    assert!(log.admit(1, true, start));
    assert!(!log.admit(1, true, start + Duration::from_secs(4)));
    assert!(log.admit(1, true, start + Duration::from_secs(5)));
    for step in 2..200u64 {
        log.admit(1, true, start + Duration::from_secs(5 * step));
    }
    assert_eq!(log.emitted, ROSTER_STATE_MAX);
    assert!(!log.admit(1, true, start + Duration::from_secs(5_000)));
    assert!(log.admit(2, true, start + Duration::from_secs(5_000)));
    assert_eq!(log.emitted, 1);
}

/// Evidence class: synthetic. The unconfirmed slot-scores line needs scored rows, waits 5 s
/// between lines, stops at 60 per session and starts over for a new session.
#[test]
fn slot_scores_log_is_rate_limited_per_session() {
    let start = Instant::now();
    let mut log = SlotScoresLog::default();
    assert!(!log.admit(1, 0, false, start));
    assert_eq!(log.emitted(false), 0);
    assert!(log.admit(1, 10, false, start));
    assert!(!log.admit(1, 10, false, start + Duration::from_millis(4_999)));
    assert!(log.admit(1, 10, false, start + Duration::from_secs(5)));
    for step in 2..200u64 {
        log.admit(1, 10, false, start + Duration::from_secs(5 * step));
    }
    assert_eq!(log.emitted(false), SLOT_SCORES_UNCONFIRMED_MAX);
    assert_eq!(SLOT_SCORES_UNCONFIRMED_MAX, 60);
    assert_eq!(log.emitted(true), 0);
    assert!(!log.admit(1, 10, false, start + Duration::from_secs(5_000)));
    assert!(log.admit(2, 10, false, start + Duration::from_secs(5_000)));
    assert_eq!(log.emitted(false), 1);
}

/// Evidence class: synthetic. The 2026-12-10 20:11 match: false openings used the whole
/// unconfirmed budget, yet a confirmed read later in the session (and right after an
/// unconfirmed line) is still admitted, because the kinds have separate budgets and spacing.
#[test]
fn slot_scores_confirmed_line_is_not_starved_by_unconfirmed_lines() {
    let start = Instant::now();
    let at = |s: u64| start + Duration::from_secs(s);
    let mut log = SlotScoresLog::default();
    for step in 0..SLOT_SCORES_UNCONFIRMED_MAX as u64 {
        assert!(log.admit(1, 10, false, at(5 * step)));
    }
    let last = 5 * (SLOT_SCORES_UNCONFIRMED_MAX as u64 - 1);
    assert!(
        !log.admit(1, 10, false, at(last + 5)),
        "unconfirmed budget used up"
    );
    // Same instant as the last unconfirmed line: spacing is per kind.
    assert!(log.admit(1, 10, true, at(last)));
    assert_eq!(log.emitted(true), 1);
    assert_eq!(log.emitted(false), SLOT_SCORES_UNCONFIRMED_MAX);
    // A confirmed read without scored rows still uses no budget.
    assert!(!log.admit(1, 0, true, at(last + 100)));
    assert_eq!(log.emitted(true), 1);
}

/// Evidence class: synthetic. Confirmed lines wait 5 s between them (independent of
/// unconfirmed ones), stop at 30 per session and start over for a new session.
#[test]
fn slot_scores_confirmed_budget_is_capped_and_spaced() {
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let mut log = SlotScoresLog::default();
    assert!(log.admit(1, 10, true, at(0)));
    assert!(!log.admit(1, 10, true, at(4_999)), "confirmed spacing");
    assert!(
        log.admit(1, 10, false, at(1_000)),
        "unconfirmed not held by confirmed"
    );
    assert!(!log.admit(1, 10, false, at(5_999)), "unconfirmed spacing");
    assert!(log.admit(1, 10, true, at(5_000)));
    for step in 2..200u64 {
        log.admit(1, 10, true, at(5_000 * step));
    }
    assert_eq!(log.emitted(true), SLOT_SCORES_CONFIRMED_MAX);
    assert_eq!(SLOT_SCORES_CONFIRMED_MAX, 30);
    assert!(!log.admit(1, 10, true, at(5_000_000)));
    assert_eq!(log.emitted(false), 1);
    assert!(
        log.admit(1, 10, false, at(5_000_000)),
        "unconfirmed budget unaffected"
    );
    assert!(log.admit(2, 10, true, at(5_000_000)));
    assert_eq!((log.emitted(true), log.emitted(false)), (1, 0));
}

/// Evidence class: synthetic. An unconfirmed read where all 10 rows abstain (the 2026-12-10
/// 16:12 match) is admitted (from the unconfirmed budget), and the merge keeps abstain
/// codes (no row turns into code 3).
#[test]
fn slot_scores_are_admitted_for_unconfirmed_all_abstain_reads() {
    use crate::scoreboard_reader::{SlotScore, SlotScoreReason as R};
    let abstain = SlotScore {
        best: Some(0.41),
        margin: Some(0.03),
        reason: R::BelowThreshold,
        flat: false,
    };
    let none: Vec<Option<String>> = vec![None; 10];
    let scores = slot_scores_after_merge(vec![abstain; 10], true, &none);
    assert!(scores.iter().all(|s| s.reason == R::BelowThreshold));
    let start = Instant::now();
    let mut log = SlotScoresLog::default();
    assert!(log.admit(7, scores.len(), false, start));
    assert!(!log.admit(7, scores.len(), false, start + Duration::from_secs(1)));
    assert!(log.admit(7, scores.len(), false, start + Duration::from_secs(5)));
    assert_eq!(log.emitted(false), 2);
    let line = crate::scoreboard_reader::encode_slot_scores(&scores);
    assert_eq!(line.reasons, "1111111111");
    assert_eq!(line.best_x100, "41,41,41,41,41,41,41,41,41,41");
    assert_eq!(line.second_x100, "38,38,38,38,38,38,38,38,38,38");
}

/// Evidence class: synthetic. A row the matcher accepted but the roster did not take from
/// this read is coded 3; other codes and an unmerged read are left alone.
#[test]
fn slot_scores_mark_roster_rejected_rows_only_after_a_merge() {
    use crate::scoreboard_reader::{SlotScore, SlotScoreReason as R};
    let row = |reason| SlotScore {
        best: Some(0.9),
        margin: Some(0.2),
        reason,
        flat: false,
    };
    let scores = vec![row(R::ReadOk), row(R::ReadOk), row(R::BelowThreshold)];
    let confirmed = vec![Some("a".to_owned()), None, None];
    let reasons = |scores: Vec<SlotScore>| scores.iter().map(|s| s.reason).collect::<Vec<_>>();
    assert_eq!(
        reasons(slot_scores_after_merge(scores.clone(), true, &confirmed)),
        vec![R::ReadOk, R::RosterRejected, R::BelowThreshold]
    );
    assert_eq!(
        reasons(slot_scores_after_merge(scores, false, &confirmed)),
        vec![R::ReadOk, R::ReadOk, R::BelowThreshold]
    );
}

/// Evidence class: synthetic. Only rows coded 3 whose slot holds a DIFFERENT hero are
/// conflicts; duplicates (slot empty), agreements and other codes are not.
#[test]
fn roster_conflicts_are_reason_3_rows_held_by_another_hero() {
    use crate::scoreboard_reader::{ScoreboardHero, SlotScore, SlotScoreReason as R};
    let row = |reason, best| SlotScore {
        best: Some(best),
        margin: Some(0.38),
        reason,
        flat: false,
    };
    let read = |id: &str| {
        Some(ScoreboardHero {
            hero_id: id.to_owned(),
            confidence: 0.93,
        })
    };
    let scores = vec![
        row(R::ReadOk, 0.9),          // agreed
        row(R::RosterRejected, 0.93), // conflict
        row(R::RosterRejected, 0.88), // duplicate: slot empty
        row(R::BelowThreshold, 0.5),  // abstained, slot held
        row(R::RosterRejected, 0.91), // reason 3 but same hero held: not a conflict
    ];
    let readings = vec![read("a"), read("b"), read("c"), None, read("e")];
    let held = vec![Some("a"), Some("x"), None, Some("d"), Some("e")];
    let conflicts = roster_conflicts(&scores, &readings, &held);
    assert_eq!(
        conflicts,
        vec![RosterConflict {
            row: 1,
            held_hero_id: "x".to_owned(),
            read_hero_id: "b".to_owned(),
            best: 0.93,
            margin: 0.38,
        }]
    );
    // Short inputs never panic.
    assert!(roster_conflicts(&scores, &readings[..1], &held).is_empty());
}

/// Evidence class: synthetic. Conflict lines: one per row per 30 s (other rows independent),
/// at most 20 per session, counters reset for a new session.
#[test]
fn roster_conflict_log_is_rate_limited_per_row_and_session() {
    let start = Instant::now();
    let mut log = RosterConflictLog::default();
    assert!(log.admit(1, 1, start));
    assert!(!log.admit(1, 1, start + Duration::from_millis(29_999)));
    assert!(log.admit(1, 2, start + Duration::from_secs(1)));
    assert!(log.admit(1, 1, start + Duration::from_secs(30)));
    assert!(!log.admit(1, crate::draft_bar::SLOT_COUNT, start));
    assert_eq!(log.emitted, 3);
    for step in 2..100u64 {
        log.admit(1, 0, start + Duration::from_secs(30 * step));
    }
    assert_eq!(log.emitted, ROSTER_CONFLICT_MAX);
    assert_eq!(ROSTER_CONFLICT_MAX, 20);
    assert!(!log.admit(1, 9, start + Duration::from_secs(10_000)));
    assert!(log.admit(2, 1, start + Duration::from_secs(10_000)));
    assert_eq!(log.emitted, 1);
}

/// Evidence class: synthetic. Array log values are dropped by the logger, so the false-open
/// rows are joined into one string.
#[test]
fn join_csv_keeps_negative_markers() {
    assert_eq!(join_csv(&[12, -1, 3]), "12,-1,3");
    assert_eq!(join_csv(&[]), "");
}

//! Synthetic tests of the Lab debug clips (design section 3). No capture device, no live data:
//! synthetic BGRA frames, a temporary folder and an injected clock.

use super::*;
use flate2::read::ZlibDecoder;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};

const SB_WIDTH: u32 = 620;
const SB_HEIGHT: u32 = 730;
const SB_BYTES: usize = 620 * 730 * 4;

fn temp_root(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let path = std::env::temp_dir().join(format!(
        "kohbor-lab-debug-clips-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn pixels(width: u32, height: u32, seed: u8) -> Vec<u8> {
    (0..width as usize * height as usize)
        .flat_map(|index| {
            let value = (index as u32)
                .wrapping_mul(31)
                .wrapping_add(u32::from(seed)) as u8;
            [value, value.wrapping_add(seed), seed, 255]
        })
        .collect()
}

fn meta(at: Instant, flat_rows: u8) -> FrameMeta {
    FrameMeta {
        at,
        game_clock_s: 600,
        edge_event: "none",
        read_due: false,
        coarse: true,
        flat: flat_rows >= 7,
        rows_pass: 9,
        flat_rows,
        row_mean: [30; SLOT_COUNT],
        row_sd_x10: [5; SLOT_COUNT],
        occluded_rows_mask: 0,
    }
}

fn small_frame(seed: u8, at: Instant) -> ClipFrame {
    ClipFrame {
        pixels: Arc::from(pixels(32, 24, seed)),
        width: 32,
        height: 24,
        stride: 32 * 4,
        meta: meta(at, 8),
    }
}

fn full_frame(seed: u8, at: Instant, flat_rows: u8) -> ClipFrame {
    ClipFrame {
        pixels: Arc::from(pixels(SB_WIDTH, SB_HEIGHT, seed)),
        width: SB_WIDTH,
        height: SB_HEIGHT,
        stride: SB_WIDTH * 4,
        meta: meta(at, flat_rows),
    }
}

const OPEN: PanelCheck = PanelCheck {
    coarse: true,
    flat: true,
};

fn at(base: Instant, ms: u64) -> Instant {
    base + Duration::from_millis(ms)
}

/// Feed `count` small samples 300 ms apart starting at `start_ms`; returns the finished jobs.
fn feed(core: &Core, base: Instant, start_ms: u64, count: u64, epoch: u64) -> Vec<ClipJob> {
    (0..count)
        .filter_map(|step| {
            let now = at(base, start_ms + step * 300);
            core.sample(small_frame(step as u8, now), OPEN, true, epoch, now)
        })
        .collect()
}

fn unconfirmed(emitted: u32) -> Trigger {
    Trigger::unconfirmed_read(emitted, 3, Some(612))
}

fn decode_png(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let mut cursor = 8;
    let (mut width, mut height, mut compressed) = (0, 0, Vec::new());
    while cursor < bytes.len() {
        let length = u32::from_be_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
        let kind = &bytes[cursor + 4..cursor + 8];
        let data = &bytes[cursor + 8..cursor + 8 + length];
        if kind == b"IHDR" {
            width = u32::from_be_bytes(data[0..4].try_into().unwrap());
            height = u32::from_be_bytes(data[4..8].try_into().unwrap());
        } else if kind == b"IDAT" {
            compressed.extend_from_slice(data);
        }
        cursor += 12 + length;
    }
    let mut raw = Vec::new();
    ZlibDecoder::new(compressed.as_slice())
        .read_to_end(&mut raw)
        .unwrap();
    let row = width as usize * 4 + 1;
    let rgba = raw
        .chunks_exact(row)
        .flat_map(|line| line[1..].to_vec())
        .collect();
    (width, height, rgba)
}

fn bgra_to_rgba(bgra: &[u8]) -> Vec<u8> {
    bgra.chunks_exact(4)
        .flat_map(|pixel| [pixel[2], pixel[1], pixel[0], pixel[3]])
        .collect()
}

/// A complete clip of 8 ring + 2 post small frames.
fn complete_job(core: &Core, base: Instant, epoch: u64) -> ClipJob {
    assert!(feed(core, base, 0, 8, epoch).is_empty());
    assert_eq!(
        core.trigger(unconfirmed(4), epoch, at(base, 2100)),
        TriggerOutcome::Accepted
    );
    let mut jobs = feed(core, base, 2400, 2, epoch);
    assert_eq!(jobs.len(), 1);
    jobs.remove(0)
}

// 1. Gate
#[test]
fn gate_is_off_unless_both_switches_are_one() {
    assert!(!gate_enabled(None, None));
    assert!(!gate_enabled(Some("1"), None));
    assert!(!gate_enabled(None, Some("1")));
    assert!(!gate_enabled(Some("1"), Some("0")));
    assert!(!gate_enabled(Some("true"), Some("1")));
    assert!(gate_enabled(Some("1"), Some("1")));
}

#[test]
fn gate_off_creates_no_service_folder_or_thread_and_hooks_are_no_ops() {
    let data_dir = temp_root("gate");
    assert_eq!(initialize_if(false, &data_dir), Ok(false));
    assert!(!data_dir.join("lab").exists(), "no folder is created");
    assert!(SERVICE.get().is_none(), "no service exists");
    let pixels = pixels(SB_WIDTH, SB_HEIGHT, 1);
    let frame = ScoreboardFrame {
        pixels: &pixels,
        width: SB_WIDTH,
        height: SB_HEIGHT,
        stride: SB_WIDTH * 4,
        occluded_rows: [false; SLOT_COUNT],
    };
    let now = Instant::now();
    on_scoreboard_sample(&frame, OPEN, EdgeEvent::Opened, true, true, 1, Some(5), now);
    trigger(unconfirmed(1), 1, now);
    assert!(SERVICE.get().is_none());
    assert!(!data_dir.join("lab").exists());
}

// 2. Ring bound
#[test]
fn ring_keeps_the_last_eight_full_size_crops() {
    let core = Core::default();
    let base = Instant::now();
    for step in 0..12_u64 {
        let now = at(base, step * 300);
        assert!(core
            .sample(full_frame(step as u8, now, 8), OPEN, true, 1, now)
            .is_none());
    }
    assert_eq!(core.ring_len(), RING_FRAMES);
    let state = core.lock();
    let bytes: usize = state.ring.iter().map(|frame| frame.pixels.len()).sum();
    assert_eq!(bytes, 8 * 1_810_400);
    assert_eq!(SB_BYTES, 1_810_400);
    let seeds: Vec<u8> = state.ring.iter().map(|frame| frame.pixels[2]).collect();
    assert_eq!(
        seeds,
        (4..12).collect::<Vec<u8>>(),
        "oldest frames evicted first"
    );
}

#[test]
fn clip_frame_copies_the_crop_and_records_panel_numbers() {
    let pixels = pixels(SB_WIDTH, SB_HEIGHT, 7);
    let mut occluded = [false; SLOT_COUNT];
    occluded[0] = true;
    let frame = ScoreboardFrame {
        pixels: &pixels,
        width: SB_WIDTH,
        height: SB_HEIGHT,
        stride: SB_WIDTH * 4,
        occluded_rows: occluded,
    };
    let now = Instant::now();
    let copy = clip_frame(&frame, OPEN, EdgeEvent::Opened, true, Some(42), now).unwrap();
    assert_eq!(&copy.pixels[..], &pixels[..], "exact copy");
    assert_eq!(copy.meta.occluded_rows_mask, 1);
    assert_eq!(copy.meta.row_mean[0], -1, "masked row");
    assert_eq!(copy.meta.edge_event, "opened");
    assert_eq!(copy.meta.game_clock_s, 42);
    let bad = ScoreboardFrame {
        pixels: &pixels[..100],
        ..frame
    };
    assert!(clip_frame(&bad, OPEN, EdgeEvent::None, false, None, now).is_none());
}

// 3. Epoch change
#[test]
fn a_new_session_clears_the_ring_and_discards_a_pending_clip() {
    let core = Core::default();
    let base = Instant::now();
    feed(&core, base, 0, 8, 1);
    assert_eq!(
        core.trigger(unconfirmed(1), 1, at(base, 2100)),
        TriggerOutcome::Accepted
    );
    let now = at(base, 2400);
    assert!(core
        .sample(small_frame(50, now), OPEN, true, 2, now)
        .is_none());
    assert_eq!(core.ring_len(), 1, "only the new session's frame");
    assert!(
        core.take_expired(at(base, 60_000)).is_none(),
        "old pending dropped"
    );
    assert_eq!(
        core.trigger(unconfirmed(1), 1, at(base, 2500)),
        TriggerOutcome::Ignored,
        "a trigger of the old session is ignored"
    );
    assert_eq!(
        core.trigger(unconfirmed(1), 2, at(base, 2500)),
        TriggerOutcome::Accepted,
        "the new session is not busy and has fresh counters"
    );
}

// 4. Frame age
#[test]
fn frames_older_than_five_seconds_are_left_out() {
    let core = Core::default();
    let base = Instant::now();
    feed(&core, base, 0, 3, 1); // at 0, 300, 600 ms
    let now = at(base, 5_400);
    core.sample(small_frame(9, now), OPEN, true, 1, now);
    assert_eq!(
        core.trigger(unconfirmed(1), 1, now),
        TriggerOutcome::Accepted
    );
    let job = core.take_expired(at(base, 10_000)).unwrap();
    let ages: Vec<u64> = job
        .frames
        .iter()
        .map(|frame| now.duration_since(frame.meta.at).as_millis() as u64)
        .collect();
    assert_eq!(ages, vec![4_800, 0], "the 0 and 300 ms frames are too old");
}

// 5. Trigger + 2 post samples -> 10 PNGs + clip.json, exact pixels
#[test]
fn a_clip_writes_ten_numbered_pngs_and_a_sidecar_with_exact_pixels() {
    let core = Core::default();
    let base = Instant::now();
    let job = complete_job(&core, base, 7);
    assert_eq!(job.frames.len(), FRAMES_PER_CLIP);
    assert_eq!(job.post_frames_missing(), 0);
    let root = temp_root("write").join("lab").join(FOLDER);
    let mut writer = ClipWriter::new(root.clone(), TOTAL_CAP_BYTES);
    writer.prepare().unwrap();
    let WriteOutcome::Saved(saved) = writer.write(&job).unwrap() else {
        panic!("saved");
    };
    assert_eq!(saved.folder, "clip_0001");
    assert_eq!(saved.frames, 10);
    let dir = root.join(&saved.folder);
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut expected: Vec<String> = (0..10).map(frame_file).collect();
    expected.push("clip.json".to_owned());
    expected.sort();
    assert_eq!(names, expected, "no temporary file is left");
    for (index, frame) in job.frames.iter().enumerate() {
        let (width, height, rgba) = decode_png(&fs::read(dir.join(frame_file(index))).unwrap());
        assert_eq!((width, height), (frame.width, frame.height));
        assert_eq!(rgba, bgra_to_rgba(&frame.pixels), "frame {index} lossless");
    }
    let on_disk = super::super::minimap_recorder::directory_bytes(&dir).unwrap();
    assert_eq!(saved.bytes, on_disk, "reported bytes equal the files");
    let sidecar: Value = serde_json::from_slice(&fs::read(dir.join("clip.json")).unwrap()).unwrap();
    assert_eq!(sidecar["frames"].as_array().unwrap().len(), 10);
    assert_eq!(sidecar["frames"][9]["post_trigger"], true);
    assert_eq!(sidecar["frames"][7]["post_trigger"], false);
    assert!(sidecar["frames"][0]["t_rel_ms"].as_i64().unwrap() < 0);
    assert_eq!(sidecar["post_frames_missing"], 0);
    assert_eq!(sidecar["redaction"], "none: frames are unredacted");
}

// 6. Post timeout
#[test]
fn without_post_samples_the_clip_is_written_with_eight_frames_after_the_timeout() {
    let core = Core::default();
    let base = Instant::now();
    feed(&core, base, 0, 8, 1);
    let trigger_at = at(base, 2100);
    assert_eq!(
        core.trigger(unconfirmed(1), 1, trigger_at),
        TriggerOutcome::Accepted
    );
    assert!(
        core.take_expired(at(base, 3_500)).is_none(),
        "not before 1.5 s"
    );
    let job = core.take_expired(at(base, 3_600)).unwrap();
    assert_eq!(job.frames.len(), 8);
    assert_eq!(job.post_frames_missing(), 2);
    let root = temp_root("timeout");
    let mut writer = ClipWriter::new(root.clone(), TOTAL_CAP_BYTES);
    writer.prepare().unwrap();
    let WriteOutcome::Saved(saved) = writer.write(&job).unwrap() else {
        panic!("saved");
    };
    let sidecar: Value =
        serde_json::from_slice(&fs::read(root.join(&saved.folder).join("clip.json")).unwrap())
            .unwrap();
    assert_eq!(sidecar["post_frames_missing"], 2);
    // A sample that arrives after the deadline finishes the clip without itself.
    feed(&core, base, 20_000, 1, 1);
    core.finished(1, None);
    assert_eq!(
        core.trigger(unconfirmed(2), 1, at(base, 20_100)),
        TriggerOutcome::Accepted
    );
    let late = at(base, 22_000);
    let job = core
        .sample(small_frame(1, late), OPEN, true, 1, late)
        .unwrap();
    assert_eq!(job.post_frames, 0);
}

// 7. Non-blocking hand-off
#[test]
fn a_full_worker_queue_skips_the_clip_without_waiting() {
    let core = Core::default();
    let base = Instant::now();
    let (sender, _receiver) = sync_channel::<ClipJob>(QUEUE_CAPACITY);
    let first = complete_job(&core, base, 1);
    assert!(core.dispatch(&sender, first), "queue had room");
    core.finished(1, None);
    let second = complete_job(&core, at(base, 20_000), 1);
    let started = Instant::now();
    assert!(!core.dispatch(&sender, second), "full queue: dropped");
    assert!(
        started.elapsed() < Duration::from_millis(50),
        "returns immediately"
    );
    assert_eq!(core.skipped(SkipReason::Busy), 1);
    assert!(!core.lock().busy, "a dropped clip frees the slot");
}

// 8. Rate limits
#[test]
fn one_clip_in_flight_and_ten_second_spacing() {
    let core = Core::default();
    let base = Instant::now();
    feed(&core, base, 0, 8, 1);
    assert_eq!(
        core.trigger(unconfirmed(1), 1, at(base, 2_100)),
        TriggerOutcome::Accepted
    );
    assert_eq!(
        core.trigger(unconfirmed(2), 1, at(base, 2_200)),
        TriggerOutcome::Skipped(SkipReason::Busy)
    );
    assert!(core.take_expired(at(base, 9_000)).is_some());
    core.finished(1, None);
    assert_eq!(
        core.trigger(unconfirmed(3), 1, at(base, 12_000)),
        TriggerOutcome::Skipped(SkipReason::Spacing),
        "9.9 s after the last clip"
    );
    feed(&core, base, 12_100, 1, 1);
    assert_eq!(
        core.trigger(unconfirmed(4), 1, at(base, 12_100)),
        TriggerOutcome::Accepted
    );
}

fn accept_and_finish(core: &Core, trigger: Trigger, now: Instant) -> TriggerOutcome {
    core.sample(small_frame(1, now), OPEN, true, 1, now);
    let outcome = core.trigger(trigger, 1, now);
    if outcome == TriggerOutcome::Accepted {
        core.take_expired(now + POST_TIMEOUT).unwrap();
        core.finished(1, None);
    }
    outcome
}

#[test]
fn per_kind_and_per_session_caps() {
    let core = Core::default();
    let base = Instant::now();
    let mut clock = 0_u64;
    let mut next = || {
        clock += 11_000;
        at(base, clock)
    };
    for index in 0..6 {
        assert_eq!(
            accept_and_finish(&core, unconfirmed(index), next()),
            TriggerOutcome::Accepted
        );
    }
    assert_eq!(
        accept_and_finish(&core, unconfirmed(7), next()),
        TriggerOutcome::Skipped(SkipReason::KindCap),
        "T2 at most 6"
    );
    for index in 0..6 {
        assert_eq!(
            accept_and_finish(&core, Trigger::false_open_suspect(index, 1, None), next()),
            TriggerOutcome::Accepted
        );
    }
    for index in 0..4 {
        assert_eq!(
            accept_and_finish(&core, Trigger::abstained_rows(index, 1, None), next()),
            TriggerOutcome::Accepted
        );
    }
    assert_eq!(
        accept_and_finish(&core, Trigger::abstained_rows(9, 1, None), next()),
        TriggerOutcome::Skipped(SkipReason::KindCap),
        "T3 at most 4"
    );
    for _ in 0..4 {
        let now = next();
        core.sample(small_frame(1, now), OPEN, true, 1, now);
        let mut state = core.lock();
        state.session.last_flat_near = None; // spacing tested separately
        drop(state);
        assert_eq!(
            core.trigger(Trigger::flat_reject_near(-1), 1, now),
            TriggerOutcome::Accepted
        );
        core.take_expired(now + POST_TIMEOUT).unwrap();
        core.finished(1, None);
    }
    assert_eq!(core.lock().session.clips, CLIPS_PER_SESSION);
    assert_eq!(
        accept_and_finish(&core, Trigger::false_open_suspect(99, 1, None), next()),
        TriggerOutcome::Skipped(SkipReason::SessionCap),
        "the 21st clip of a session is skipped"
    );
}

#[test]
fn flat_reject_near_is_spaced_thirty_seconds() {
    let core = Core::default();
    let base = Instant::now();
    assert_eq!(
        accept_and_finish(&core, Trigger::flat_reject_near(100), at(base, 0)),
        TriggerOutcome::Accepted
    );
    assert_eq!(
        accept_and_finish(&core, Trigger::flat_reject_near(100), at(base, 20_000)),
        TriggerOutcome::Skipped(SkipReason::Spacing)
    );
    assert_eq!(
        accept_and_finish(&core, unconfirmed(1), at(base, 20_000)),
        TriggerOutcome::Accepted,
        "other kinds only need 10 s"
    );
    assert_eq!(
        accept_and_finish(&core, Trigger::flat_reject_near(100), at(base, 30_500)),
        TriggerOutcome::Accepted
    );
}

// 9. T4 predicate
#[test]
fn flat_reject_near_fires_only_for_five_or_six_flat_rows_after_a_coarse_pass() {
    let coarse_only = PanelCheck {
        coarse: true,
        flat: false,
    };
    let neither = PanelCheck {
        coarse: false,
        flat: false,
    };
    let fired: Vec<usize> = (0..=10)
        .filter(|rows| flat_reject_near(true, coarse_only, *rows))
        .collect();
    assert_eq!(fired, vec![5, 6]);
    assert!(!flat_reject_near(true, neither, 5));
    assert!(
        !flat_reject_near(true, OPEN, 6),
        "an open panel is not a reject"
    );
    assert!(!flat_reject_near(false, coarse_only, 6), "stale epoch");
    // Through the sample path: a coarse-only frame with 6 flat rows starts a clip.
    let core = Core::default();
    let base = Instant::now();
    let now = at(base, 0);
    let mut frame = small_frame(1, now);
    frame.meta.flat_rows = 6;
    core.sample(frame, coarse_only, true, 1, now);
    let job = core.take_expired(at(base, 2_000)).unwrap();
    assert_eq!(job.trigger.kind, TriggerKind::FlatRejectNear);
    assert_eq!(job.trigger.log_emitted, -1);
    assert_eq!(job.trigger.game_clock_s, 600);
}

// 10. Cap: stop, never delete; stale partial cleanup and link safety
#[test]
fn at_the_cap_saving_stops_and_nothing_is_deleted() {
    let core = Core::default();
    let base = Instant::now();
    let job = complete_job(&core, base, 1);
    let root = temp_root("cap");
    let old = root.join("clip_0001");
    fs::create_dir(&old).unwrap();
    fs::write(old.join("sb_00.png"), vec![0_u8; 50_000]).unwrap();
    let bound = ClipWriter::bound(&job);
    let mut writer = ClipWriter::new(root.clone(), 50_000 + bound - 1);
    writer.prepare().unwrap();
    assert_eq!(writer.write(&job), Ok(WriteOutcome::CapReached));
    assert_eq!(
        fs::read(old.join("sb_00.png")).unwrap().len(),
        50_000,
        "old clip kept"
    );
    let names: Vec<_> = fs::read_dir(&root).unwrap().collect();
    assert_eq!(names.len(), 1, "no new folder");
    let logs = crate::logging::collect_test_logs(|| {
        handle_outcome(&core, &job, Ok(WriteOutcome::CapReached));
    });
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].event, "lab_debug_clip_cap_reached");
    assert_eq!(logs[0].level, crate::logging::Level::Warn);
    assert_eq!(
        accept_and_finish(&core, unconfirmed(2), at(base, 30_000)),
        TriggerOutcome::Skipped(SkipReason::Stopped),
        "stopped for the rest of the session"
    );
    // A new session tries again (the owner may have deleted clips).
    let now = at(base, 40_000);
    core.sample(small_frame(1, now), OPEN, true, 2, now);
    assert_eq!(
        core.trigger(unconfirmed(1), 2, now),
        TriggerOutcome::Accepted
    );
    // Exactly at the bound the clip fits.
    let mut roomy = ClipWriter::new(root.clone(), 50_000 + bound);
    roomy.prepare().unwrap();
    assert!(matches!(roomy.write(&job), Ok(WriteOutcome::Saved(_))));
}

#[test]
fn start_removes_only_own_stale_partials_and_never_follows_links() {
    let root = temp_root("partial");
    let outside = temp_root("outside");
    fs::write(outside.join("keep.txt"), b"outside").unwrap();
    let stale = root.join("clip_0003.partial");
    fs::create_dir(&stale).unwrap();
    fs::write(stale.join("sb_00.png"), b"x").unwrap();
    fs::create_dir(root.join("clip_0002")).unwrap();
    fs::create_dir(root.join("notes")).unwrap();
    fs::write(root.join("clip_0009.partial.txt"), b"not ours").unwrap();
    let linked = root.join("clip_0010.partial");
    #[cfg(windows)]
    let link_made = std::os::windows::fs::symlink_dir(&outside, &linked).is_ok();
    #[cfg(not(windows))]
    let link_made = std::os::unix::fs::symlink(&outside, &linked).is_ok();
    let mut writer = ClipWriter::new(root.clone(), TOTAL_CAP_BYTES);
    writer.prepare().unwrap();
    assert!(!stale.exists(), "own stale partial removed");
    assert!(root.join("clip_0002").is_dir());
    assert!(root.join("notes").is_dir());
    assert!(root.join("clip_0009.partial.txt").is_file());
    assert!(
        outside.join("keep.txt").is_file(),
        "a link is never followed"
    );
    if link_made {
        assert!(
            fs::symlink_metadata(&linked).is_ok(),
            "the link itself stays"
        );
        assert_eq!(writer.next_number, 11);
    } else {
        assert_eq!(writer.next_number, 4);
    }
    // A file where the root should be is refused.
    let file_root = temp_root("fileroot").join("lab-debug-clips");
    fs::write(&file_root, b"x").unwrap();
    assert_eq!(
        ClipWriter::new(file_root, TOTAL_CAP_BYTES).prepare(),
        Err("LAB_DEBUG_CLIP_PATH_INVALID".to_owned())
    );
}

// 11. Atomic writes
#[test]
fn a_failed_write_leaves_no_clip_folder_and_counts_no_bytes() {
    let core = Core::default();
    let base = Instant::now();
    let mut job = complete_job(&core, base, 1);
    let broken = ClipFrame {
        pixels: Arc::from(vec![0_u8; 10]),
        width: 32,
        height: 24,
        stride: 128,
        meta: meta(at(base, 0), 8),
    };
    job.frames[5] = Arc::new(broken);
    let root = temp_root("atomic");
    let mut writer = ClipWriter::new(root.clone(), TOTAL_CAP_BYTES);
    writer.prepare().unwrap();
    assert_eq!(
        writer.write(&job),
        Err("LAB_DEBUG_CLIP_ENCODE_FAILED".to_owned())
    );
    assert_eq!(
        fs::read_dir(&root).unwrap().count(),
        0,
        "no final or partial folder"
    );
    assert_eq!(writer.total(1).unwrap(), 0);
    let logs = crate::logging::collect_test_logs(|| {
        handle_outcome(&core, &job, Err("LAB_DEBUG_CLIP_ENCODE_FAILED".to_owned()));
    });
    assert_eq!(logs[0].event, "lab_debug_clip_failed");
    assert_eq!(
        logs[0].fields["code"].as_str(),
        Some("LAB_DEBUG_CLIP_ENCODE_FAILED")
    );
    assert_eq!(
        accept_and_finish(&core, unconfirmed(2), at(base, 30_000)),
        TriggerOutcome::Skipped(SkipReason::Stopped)
    );
}

// 12 + 13. Log line and sidecar cross-reference
#[test]
fn the_saved_line_is_path_free_and_matches_clip_json() {
    let core = Core::default();
    let base = Instant::now();
    let job = complete_job(&core, base, 1_234);
    let root = temp_root("xref");
    let mut writer = ClipWriter::new(root.clone(), TOTAL_CAP_BYTES);
    writer.prepare().unwrap();
    let WriteOutcome::Saved(saved) = writer.write(&job).unwrap() else {
        panic!("saved");
    };
    let logs = crate::logging::collect_test_logs(|| log_saved(&job, &saved));
    assert_eq!(logs.len(), 1);
    let line = &logs[0];
    assert_eq!(line.event, "lab_debug_clip_saved");
    assert_eq!(line.module, "lab");
    let fields = line.fields.as_object().unwrap();
    let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec![
            "bytes",
            "emitted",
            "folder",
            "frames",
            "game_clock_s",
            "id",
            "opening",
            "post_frames_missing",
            "trigger",
            "trigger_event"
        ]
    );
    assert!(fields.len() <= 16);
    for (key, value) in fields {
        assert!(value.is_string() || value.is_number(), "{key} is a scalar");
        if let Some(text) = value.as_str() {
            assert!(
                !text.contains('\\') && !text.contains('/') && !text.contains(':'),
                "{key} carries no path"
            );
        }
    }
    assert_eq!(fields["folder"], "clip_0001");
    assert_eq!(fields["id"], "1234-1");
    assert_eq!(fields["trigger"], "unconfirmed_read");
    assert_eq!(fields["trigger_event"], "scoreboard_slot_scores");
    let sidecar_text = fs::read_to_string(root.join("clip_0001").join("clip.json")).unwrap();
    let sidecar: Value = serde_json::from_str(&sidecar_text).unwrap();
    assert_eq!(sidecar["clip_id"], fields["id"]);
    assert_eq!(sidecar["folder"], fields["folder"]);
    assert_eq!(sidecar["trigger"]["kind"], fields["trigger"]);
    assert_eq!(sidecar["trigger"]["log_event"], fields["trigger_event"]);
    assert_eq!(sidecar["trigger"]["log_emitted"], fields["emitted"]);
    assert_eq!(sidecar["trigger"]["opening"], fields["opening"]);
    assert_eq!(sidecar["trigger"]["game_clock_s"], fields["game_clock_s"]);
    // The inputs of the trigger (as the scoreboard line logged them).
    assert_eq!(fields["emitted"], 4);
    assert_eq!(fields["opening"], 3);
    assert_eq!(fields["game_clock_s"], 612);
    // No name/text field and no path in the sidecar.
    let root_text = root.to_string_lossy().replace('\\', "\\\\");
    assert!(!sidecar_text.contains(&*root_text));
    assert!(!sidecar_text.contains("hero_id"));
    fn keys_of(value: &Value, out: &mut Vec<String>) {
        if let Some(object) = value.as_object() {
            for (key, inner) in object {
                out.push(key.clone());
                keys_of(inner, out);
            }
        } else if let Some(array) = value.as_array() {
            array.iter().for_each(|inner| keys_of(inner, out));
        }
    }
    let mut all = Vec::new();
    keys_of(&sidecar, &mut all);
    assert!(all
        .iter()
        .all(|key| !["name", "account", "match_id", "path", "text"]
            .iter()
            .any(|word| key.contains(word))));
}

#[test]
fn trigger_constructors_keep_the_log_values() {
    let suspect = Trigger::false_open_suspect(17, 9, None);
    assert_eq!(
        (suspect.log_emitted, suspect.opening, suspect.game_clock_s),
        (17, 9, -1)
    );
    assert_eq!(suspect.kind.log_event(), "scoreboard_false_open_suspect");
    let roster = Trigger::abstained_rows(2, 5, Some(1_800));
    assert_eq!(roster.kind.log_event(), "scoreboard_roster_state");
    assert_eq!(roster.game_clock_s, 1_800);
    assert_eq!(
        Trigger::flat_reject_near(-1).kind.log_event(),
        "scoreboard_diag"
    );
}

// 14. Release gate (source scan)
#[test]
fn every_debug_clip_reference_is_behind_the_lab_feature() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let lab = fs::read_to_string(src.join("lab.rs")).unwrap();
    let lines: Vec<&str> = lab.lines().collect();
    let assert_gated_module = |name: &str, file: &str| {
        let declaration = lines
            .iter()
            .position(|line| line.trim() == format!("pub(crate) mod {name};"))
            .expect("module declaration");
        assert_eq!(
            lines[declaration - 1].trim(),
            format!("#[path = \"{file}\"]")
        );
        assert_eq!(lines[declaration - 2].trim(), "#[cfg(feature = \"lab\")]");
    };
    assert_gated_module("debug_clips", "lab_debug_clips/mod.rs");
    for (index, line) in lines.iter().enumerate() {
        if line.contains("debug_clips::") {
            let guarded = lines[index.saturating_sub(3)..index]
                .iter()
                .any(|previous| previous.trim() == "#[cfg(feature = \"lab\")]");
            assert!(
                guarded,
                "lab.rs:{} is not behind the lab feature",
                index + 1
            );
        }
    }
    let hooks = src.join("capture_host").join("worker_scoreboard.rs");
    let host = fs::read_to_string(&hooks).unwrap();
    let lines: Vec<&str> = host.lines().collect();
    let mut calls = 0;
    for (index, line) in lines.iter().enumerate() {
        let call = line.contains("crate::lab::debug_clips::on_scoreboard_sample(")
            || line.contains("crate::lab::debug_clips::trigger(");
        if !call {
            continue;
        }
        calls += 1;
        let previous = lines[index - 1].trim();
        let guarded = previous == "#[cfg(feature = \"lab\")]"
            || (previous.starts_with("if ")
                && lines[index - 2].trim() == "#[cfg(feature = \"lab\")]");
        assert!(
            guarded,
            "capture_host/worker_scoreboard.rs:{} is not behind the lab feature",
            index + 1
        );
    }
    assert_eq!(calls, 4, "one sample hook and three trigger hooks");
    // No other source file refers to the module, except the one call with which the UI
    // evidence host records whether the clips are on. That whole module is lab-only.
    assert_gated_module("ui_evidence", "lab_ui_evidence/mod.rs");
    let evidence_host = src.join("lab_ui_evidence").join("host.rs");
    let references: Vec<String> = fs::read_to_string(&evidence_host)
        .unwrap()
        .lines()
        .filter(|line| line.contains("debug_clips::"))
        .map(|line| line.trim().to_owned())
        .collect();
    assert_eq!(
        references,
        ["debug_clips_enabled: crate::lab::debug_clips::requested(),"]
    );
    let mut stack = vec![src.clone()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if !path.ends_with("lab_debug_clips") {
                    stack.push(path);
                }
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path == src.join("lab.rs")
                || path == hooks
                || path == evidence_host
                || !name.ends_with(".rs")
            {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap_or_default();
            assert!(
                !text.contains("debug_clips::"),
                "{} refers to debug_clips",
                path.display()
            );
        }
    }
}

// 15. Cost (synthetic micro-benchmark, reported, not a gate)
#[test]
fn synthetic_cost_of_the_capture_copy_and_one_png_encode() {
    let source = pixels(SB_WIDTH, SB_HEIGHT, 3);
    let mut copies: Vec<Duration> = (0..200)
        .map(|_| {
            let started = Instant::now();
            let copy: Arc<[u8]> = Arc::from(source.as_slice());
            let elapsed = started.elapsed();
            assert_eq!(copy.len(), SB_BYTES);
            elapsed
        })
        .collect();
    copies.sort();
    let started = Instant::now();
    let png =
        super::super::minimap_recorder::encode_png_bgra(SB_WIDTH, SB_HEIGHT, SB_WIDTH * 4, &source)
            .unwrap();
    let encode = started.elapsed();
    eprintln!(
        "LAB_DEBUG_CLIPS_COST synthetic profile={} copy_p50_us={} copy_p99_us={} encode_ms={} png_bytes={}",
        if cfg!(debug_assertions) { "debug" } else { "release" },
        copies[100].as_micros(),
        copies[198].as_micros(),
        encode.as_millis(),
        png.len()
    );
    assert!(
        png.len() as u64 <= {
            let raw = u64::from(SB_HEIGHT) * (u64::from(SB_WIDTH) * 4 + 1);
            raw + raw / 1000 + 1024
        }
    );
}

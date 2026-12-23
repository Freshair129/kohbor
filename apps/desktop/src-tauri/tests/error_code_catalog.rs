//! Guard the host's literal error-code vocabulary against the closed catalog.
//!
//! This is a source-only guard and changes no runtime behavior. A new code must either be added by
//! a catalog amendment through the governance path in `docs/governance/DECISION-LOG.md`, or be
//! recorded here with an exact source path and reason. The scanner recognizes qualifying
//! `const NAME: &str = "CODE"` declarations and direct `Err` string literals (`Err("CODE")`,
//! `.to_owned()`, `.into()`, or `String::from`). It walks every `.rs` file under `src`; it removes
//! an exact standalone `#[cfg(test)]` module declaration/body, but does not resolve the module
//! graph or strip test-only functions/items. Out-of-line test module files under `src` are still
//! scanned. Escaped string contents are not decoded. The scanner cannot see codes built with
//! `format!`, lowercase codes such as `retention_preview_stale`, or codes carried only in payload
//! fields.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

struct UncataloguedCode {
    code: &'static str,
    sources: &'static [&'static str],
    reason: &'static str,
}

const UNCATALOGUED: &[UncataloguedCode] = &[
    UncataloguedCode {
        code: "ACCOUNT_FAKE_CONTROL_WINDOW_REQUIRED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_DATA_PROFILE_REQUIRED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_DELETE_CONFIRMATION_REQUIRED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_DELETE_FAILED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_DELETE_REAUTH_FAILED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_DISPLAY_NAME_READBACK_FAILED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_DISPLAY_NAME_REJECTED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_DISPLAY_NAME_REQUIRED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_EXPECTED_SESSION_REQUIRED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_PROFILE_NOT_EMPTY",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_PROFILE_NOT_READY",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_SIGN_IN_BLOCKED_IN_MATCH",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_SIGN_IN_FAILED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_SIGN_OUT_FAILED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_TEST_DISABLED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_TEST_PROFILE_MARKER_REQUIRED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_UNEXPECTED_CONFIRMATION",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_UNEXPECTED_DISPLAY_NAME",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_UNEXPECTED_SIGN_OUT_INPUT",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_FAKE_WEBVIEW_PROFILE_REQUIRED",
        sources: &["src/account_fake_native.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_SIGN_OUT_BLOCKED_LIVE_MATCH",
        sources: &["src/account_supabase.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ACCOUNT_SIGN_OUT_FAILED",
        sources: &["src/account_supabase.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "AUDIO_VOLUME_INVALID",
        sources: &["src/commands.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "AUDITION_BUSY",
        sources: &["src/commands.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "AUDITION_MEDIA_INVALID",
        sources: &["src/media/service.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "AUDITION_RATE_LIMITED",
        sources: &["src/commands.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "AUDITION_UNMAPPED",
        sources: &["src/media/service.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "AUDITION_VARIANT_UNAVAILABLE",
        sources: &["src/media/prewarm.rs", "src/media/service.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "BACKEND_UNAVAILABLE",
        sources: &["src/update.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "BAD_RESPONSE",
        sources: &["src/update.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "BENCHMARKS_CACHE_DELETE_FAILED",
        sources: &["src/hero_stats/benchmarks.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "BENCHMARKS_CONTROL_WINDOW_ONLY",
        sources: &["src/commands.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "BLINK_SOUND_UNREADABLE",
        sources: &["src/booster.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "BUILD_WITHOUT_UPDATER",
        sources: &["src/update.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "CAPTURE_CONFIG_INVALID",
        sources: &["src/capture_host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "CAPTURE_CONFIG_WRITE_FAILED",
        sources: &["src/capture_host/config.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "DEMO_BUSY",
        sources: &["src/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "DEMO_EVENT_UNAVAILABLE",
        sources: &["src/demo.rs", "src/media/service.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "DRAFT_STATS_CACHE_DELETE_FAILED",
        sources: &["src/hero_stats/cache.rs", "src/hero_stats/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "DRAFT_STATS_CONSENT_REQUIRED",
        sources: &["src/hero_stats/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "DRAFT_STATS_CONTROL_WINDOW_ONLY",
        sources: &["src/hero_stats/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "DRAFT_STATS_PREFS_INVALID",
        sources: &["src/hero_stats/prefs.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "DRAFT_STATS_RETRY_AFTER",
        sources: &["src/hero_stats/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "HISTORY_CORRUPT",
        sources: &["src/match_history.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "HISTORY_ENTRY_INVALID",
        sources: &["src/match_history.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "HISTORY_READ_FAILED",
        sources: &["src/match_history.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "HISTORY_WRITE_FAILED",
        sources: &["src/match_history.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "INVALID_ENEMY_SLOT",
        sources: &["src/enemy_timers.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "INVALID_GAIN",
        sources: &["src/booster.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "INVALID_LOG_LEVEL",
        sources: &["src/logging.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "INVALID_SLOT_OR_LEVEL",
        sources: &["src/enemy_timers.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "LAB_DEBUG_CLIP_PATH_INVALID",
        sources: &["src/lab_debug_clips/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "LAB_DEBUG_CLIP_WRITE_FAILED",
        sources: &["src/lab_debug_clips/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "LOG_INPUT_TOO_LARGE",
        sources: &["src/logging.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MATCH_ACTIVE",
        sources: &["src/lab.rs", "src/media/service.rs", "src/update.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MEASURE_CONTROL_WINDOW_ONLY",
        sources: &["src/measure/mod.rs"],
        reason:
            "P-HEALTH host command code (MEASURE-001); a catalog amendment is outside this slice.",
    },
    UncataloguedCode {
        code: "MEDIA_BUSY",
        sources: &["src/update.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MINIMAP_RECORDER_CONFIG_INVALID",
        sources: &["src/minimap_recorder/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MINIMAP_RECORDER_CONFIG_WRITE_FAILED",
        sources: &["src/minimap_recorder/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MINIMAP_RECORDING_ACTIVE",
        sources: &["src/minimap_recorder/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MINIMAP_RECORDING_FRAME_INVALID",
        sources: &["src/minimap_recorder/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MINIMAP_RECORDING_MATCH_INVALID",
        sources: &["src/minimap_recorder/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MINIMAP_RECORDING_NOT_FOUND",
        sources: &["src/minimap_recorder/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MINIMAP_RECORDING_PATH_INVALID",
        sources: &["src/minimap_recorder/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MINIMAP_RECORDING_READ_FAILED",
        sources: &["src/minimap_recorder/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MINIMAP_RECORDING_STORAGE_CAP",
        sources: &["src/minimap_recorder/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MINIMAP_RECORDING_WRITE_FAILED",
        sources: &["src/minimap_recorder/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MIXER_RECOVERY_INVALID",
        sources: &["src/mixer/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MIXER_RECOVERY_UNREADABLE",
        sources: &["src/mixer/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MIXER_RECOVERY_WRITE_FAILED",
        sources: &["src/mixer/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MIXER_REQUEST_INVALID",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MIXER_SESSION_UNREADABLE",
        sources: &["src/mixer/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MONITOR_SIZE_OUT_OF_RANGE",
        sources: &["src/lab.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "NETWORK",
        sources: &["src/update.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "NO_ENDPOINT",
        sources: &["src/update.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "NO_PUBKEY",
        sources: &["src/update.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "OBJECTIVE_PREFS_INVALID",
        sources: &["src/objectives/prefs.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_FAILED_CLOSED",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_HIDDEN",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_HWND_UNAVAILABLE",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_LOCKED",
        sources: &["src/orb/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_NO_ACTIVATE_UNAVAILABLE",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_NOT_REVEALED",
        sources: &["src/orb/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_NOT_RUNNING",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_NOT_UNDER_POINTER",
        sources: &["src/orb/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_PANEL_CLOSED",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_PANEL_UNPLACEABLE",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_PATCH_INVALID",
        sources: &["src/orb/mod.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_TARGET_INVALID",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_THREAD_UNAVAILABLE",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_WINDOWS_ONLY",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ORB_WRONG_WINDOW",
        sources: &["src/orb/host.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "OWN_ACCOUNT_UNAVAILABLE",
        sources: &["src/opendota.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "PACKAGE_TOO_LARGE",
        sources: &["src/media/service.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "PREVIEW_DEADLINE_OUT_OF_RANGE",
        sources: &["src/lab.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "PREVIEW_SECONDS_OUT_OF_RANGE",
        sources: &["src/lab.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "PTT_HOTKEY_TURN_ACTIVE",
        sources: &["src/ptt_hotkey.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "RECAP_WRITE_FAILED",
        sources: &["src/audio/recap.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "ROSTER_UNKNOWN",
        sources: &["src/capture_host/draft_bar.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "SIGNATURE",
        sources: &["src/update.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "SLOT_HERO_UNKNOWN",
        sources: &["src/enemy_timers.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "TIMER_CAP_REACHED",
        sources: &["src/enemy_timers.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "TIMER_RUNNING",
        sources: &["src/enemy_timers.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "MATCH_RECORDER_FOLDER_MISSING",
        sources: &["src/lab.rs"],
        reason: "LAB-004 Lab-only host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "UI_EVIDENCE_ALREADY_RUNNING",
        sources: &["src/lab.rs"],
        reason: "LAB-003 Lab-only host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "UI_EVIDENCE_BUSY",
        sources: &["src/lab_ui_evidence/host.rs"],
        reason: "LAB-003 Lab-only host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "UI_EVIDENCE_CONFIG_INVALID",
        sources: &["src/lab_ui_evidence/host.rs"],
        reason: "LAB-003 Lab-only host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "UI_EVIDENCE_CONFIG_ROLLBACK_FAILED",
        sources: &["src/lab_ui_evidence/host.rs"],
        reason: "LAB-003 Lab-only host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "UI_EVIDENCE_PATH_UNSAFE",
        sources: &["src/lab_ui_evidence/service/worker.rs"],
        reason: "LAB-003 Lab-only host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "UI_EVIDENCE_RUN_ACTIVE",
        sources: &["src/lab_ui_evidence/service.rs"],
        reason: "LAB-003 Lab-only host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "UI_EVIDENCE_RUN_NOT_FOUND",
        sources: &["src/lab_ui_evidence/service/worker.rs"],
        reason: "LAB-003 Lab-only host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "UI_EVIDENCE_START_FAILED",
        sources: &["src/lab.rs", "src/lab_ui_evidence/host.rs"],
        reason: "LAB-003 Lab-only host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "UI_EVIDENCE_OBSERVER_FAILED",
        sources: &["src/lab_ui_evidence/service.rs"],
        reason: "LAB-003 observer panic status code; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "UI_EVIDENCE_STOP_TIMEOUT",
        sources: &["src/lab.rs"],
        reason: "LAB-003 Lab-only host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "UI_EVIDENCE_VIEWER_NOT_READY",
        sources: &["src/lab.rs"],
        reason: "LAB-003 Lab-only host literal; catalog amendment is outside this guard.",
    },
    UncataloguedCode {
        code: "WINDOW_NOT_ALLOWED",
        sources: &["src/enemy_timers.rs"],
        reason: "Pre-existing host literal; catalog amendment is outside this guard.",
    },
];

#[test]
fn host_error_codes_are_catalogued_or_explicitly_allowlisted() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let catalog_path = manifest_dir.join("../../../contracts/error-catalog.json");
    let catalog_text = fs::read_to_string(&catalog_path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", catalog_path.display()));
    let catalog: serde_json::Value = serde_json::from_str(&catalog_text)
        .unwrap_or_else(|error| panic!("failed to parse {}: {error}", catalog_path.display()));
    let entries = catalog
        .get("codes")
        .and_then(serde_json::Value::as_array)
        .expect("error catalog must contain a codes array");

    let mut catalog_codes = BTreeSet::new();
    for (index, entry) in entries.iter().enumerate() {
        let code = entry
            .get("code")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| panic!("error catalog codes[{index}] needs a string code"));
        let message_key = entry
            .get("message_key")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| panic!("error catalog entry {code} needs a string message_key"));

        assert!(
            catalog_codes.insert(code.to_owned()),
            "duplicate error catalog code {code}"
        );
        assert_eq!(
            message_key,
            format!("error.{}", code.to_lowercase()),
            "error catalog message_key is inconsistent for {code}"
        );
    }

    let source_root = manifest_dir.join("src");
    let mut rust_files = Vec::new();
    collect_rust_files(&source_root, &mut rust_files);
    rust_files.sort();

    let mut found = BTreeSet::new();
    for path in rust_files {
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
        let relative_path = path
            .strip_prefix(&manifest_dir)
            .unwrap_or_else(|_| panic!("{} is outside the crate directory", path.display()))
            .to_string_lossy()
            .replace('\\', "/");
        for code in source_error_codes(&source) {
            found.insert((code, relative_path.clone()));
        }
    }

    let mut allowlisted_codes = BTreeSet::new();
    let mut allowlisted_sources = BTreeSet::new();
    for entry in UNCATALOGUED {
        assert!(
            is_error_code(entry.code),
            "UNCATALOGUED entry {} is not an exact error code",
            entry.code
        );
        assert!(
            allowlisted_codes.insert(entry.code),
            "duplicate UNCATALOGUED code {}; combine its source files into one entry",
            entry.code
        );
        assert!(
            !entry.reason.trim().is_empty()
                && !entry.reason.contains('\n')
                && !entry.reason.contains('\r'),
            "UNCATALOGUED entry {} needs a short one-line reason",
            entry.code
        );
        assert!(
            !entry.sources.is_empty(),
            "UNCATALOGUED entry {} needs at least one source file",
            entry.code
        );
        assert!(
            !catalog_codes.contains(entry.code),
            "UNCATALOGUED code {} is now in the catalog; remove this entry",
            entry.code
        );

        for source in entry.sources {
            let key = (entry.code.to_owned(), (*source).to_owned());
            assert!(
                allowlisted_sources.insert(key.clone()),
                "duplicate UNCATALOGUED source entry for {} in {}",
                entry.code,
                source
            );
            assert!(
                found.contains(&key),
                "UNCATALOGUED code {} is no longer found in {}; remove this entry",
                entry.code,
                source
            );
        }
    }

    for (code, source) in &found {
        assert!(
            catalog_codes.contains(code)
                || allowlisted_sources.contains(&(code.clone(), source.clone())),
            "host error code {code} in {source} is neither catalogued nor explicitly UNCATALOGUED"
        );
    }
}

fn collect_rust_files(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", directory.display()))
    {
        let entry = entry.expect("failed to read a source directory entry");
        let path = entry.path();
        let file_type = entry
            .file_type()
            .unwrap_or_else(|error| panic!("failed to inspect {}: {error}", path.display()));

        if file_type.is_dir() {
            collect_rust_files(&path, files);
        } else if file_type.is_file()
            && path.extension().and_then(|extension| extension.to_str()) == Some("rs")
            // A module file named tests.rs is test-only code (`#[cfg(test)] mod tests;`), so its codes are not host output.
            && path.file_name().and_then(|name| name.to_str()) != Some("tests.rs")
        {
            files.push(path);
        }
    }
}

fn source_error_codes(source: &str) -> BTreeSet<String> {
    let production = strip_test_modules(source);
    let tokens = tokenize(&production);
    let mut codes = BTreeSet::new();

    for index in 0..tokens.len() {
        if let Some((name, code)) = const_error_code_at(&tokens, index) {
            if (name == code
                || [
                    "_INVALID",
                    "_FAILED",
                    "_UNAVAILABLE",
                    "_REQUIRED",
                    "_UNSUPPORTED",
                    "_UNKNOWN",
                    "_UNAUTHORIZED",
                    "_ERROR",
                    "_CONFLICT",
                ]
                .iter()
                .any(|suffix| name.ends_with(suffix)))
                && is_error_code(code)
            {
                codes.insert(code.to_owned());
            }
        }

        if let Some(code) = direct_err_code_at(&tokens, index) {
            codes.insert(code.to_owned());
        }
    }

    codes
}

fn strip_test_modules(source: &str) -> String {
    let tokens = tokenize(source);
    let mut ranges = Vec::new();
    let mut line_start = 0;

    for line in source.split_inclusive('\n') {
        let line_end = line_start + line.len();
        if line.trim() == "#[cfg(test)]" {
            if let Some(mut index) = tokens.iter().position(|token| token.start >= line_end) {
                index = skip_attributes(&tokens, index);
                index = skip_visibility(&tokens, index);
                if identifier_at(&tokens, index) == Some("mod") {
                    if let Some(end) = module_item_end(&tokens, index) {
                        ranges.push((line_start, end));
                    }
                }
            }
        }
        line_start = line_end;
    }

    if ranges.is_empty() {
        return source.to_owned();
    }

    ranges.sort_unstable();
    let mut merged = Vec::new();
    for (start, end) in ranges {
        if let Some((_, previous_end)) = merged.last_mut() {
            if start <= *previous_end {
                *previous_end = (*previous_end).max(end);
                continue;
            }
        }
        merged.push((start, end));
    }

    let mut stripped = String::with_capacity(source.len());
    let mut cursor = 0;
    for (start, end) in merged {
        stripped.push_str(&source[cursor..start]);
        cursor = end;
    }
    stripped.push_str(&source[cursor..]);
    stripped
}

fn skip_attributes(tokens: &[Token], mut index: usize) -> usize {
    loop {
        if !is_symbol(tokens, index, b'#') || !is_symbol(tokens, index + 1, b'[') {
            return index;
        }

        let mut depth = 0;
        while index < tokens.len() {
            if is_symbol(tokens, index, b'[') {
                depth += 1;
            } else if is_symbol(tokens, index, b']') {
                depth -= 1;
                if depth == 0 {
                    index += 1;
                    break;
                }
            }
            index += 1;
        }
    }
}

fn skip_visibility(tokens: &[Token], mut index: usize) -> usize {
    if identifier_at(tokens, index) != Some("pub") {
        return index;
    }
    index += 1;
    if !is_symbol(tokens, index, b'(') {
        return index;
    }

    let mut depth = 0;
    while index < tokens.len() {
        if is_symbol(tokens, index, b'(') {
            depth += 1;
        } else if is_symbol(tokens, index, b')') {
            depth -= 1;
            if depth == 0 {
                return index + 1;
            }
        }
        index += 1;
    }
    index
}

fn module_item_end(tokens: &[Token], module_index: usize) -> Option<usize> {
    let mut boundary = module_index + 1;
    while boundary < tokens.len()
        && !is_symbol(tokens, boundary, b'{')
        && !is_symbol(tokens, boundary, b';')
    {
        boundary += 1;
    }
    if boundary == tokens.len() {
        return None;
    }
    if is_symbol(tokens, boundary, b';') {
        return Some(tokens[boundary].end);
    }

    let mut depth = 0;
    for token in &tokens[boundary..] {
        if matches!(&token.kind, TokenKind::Symbol(b'{')) {
            depth += 1;
        } else if matches!(&token.kind, TokenKind::Symbol(b'}')) {
            depth -= 1;
            if depth == 0 {
                return Some(token.end);
            }
        }
    }
    None
}

#[derive(Debug)]
struct Token {
    kind: TokenKind,
    start: usize,
    end: usize,
}

#[derive(Debug)]
enum TokenKind {
    Identifier(String),
    StringLiteral(String),
    Symbol(u8),
}

fn tokenize(source: &str) -> Vec<Token> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index].is_ascii_whitespace() {
            index += 1;
            continue;
        }
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'/') {
            index += 2;
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            continue;
        }
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
            index = block_comment_end(bytes, index);
            continue;
        }
        if let Some((value, end)) = raw_string_literal(source, index) {
            tokens.push(Token {
                kind: TokenKind::StringLiteral(value),
                start: index,
                end,
            });
            index = end;
            continue;
        }
        if bytes[index] == b'"' {
            let end = quoted_string_end(bytes, index);
            let content_end = if end > index + 1 && bytes.get(end - 1) == Some(&b'"') {
                end - 1
            } else {
                end
            };
            let value = String::from_utf8_lossy(&bytes[index + 1..content_end]).into_owned();
            tokens.push(Token {
                kind: TokenKind::StringLiteral(value),
                start: index,
                end,
            });
            index = end;
            continue;
        }
        if bytes[index] == b'\'' {
            if let Some(end) = character_literal_end(source, index) {
                index = end;
                continue;
            }
        }
        if is_identifier_start(bytes[index]) {
            let start = index;
            index += 1;
            while index < bytes.len() && is_identifier_continue(bytes[index]) {
                index += 1;
            }
            tokens.push(Token {
                kind: TokenKind::Identifier(source[start..index].to_owned()),
                start,
                end: index,
            });
            continue;
        }

        tokens.push(Token {
            kind: TokenKind::Symbol(bytes[index]),
            start: index,
            end: index + 1,
        });
        index += 1;
    }

    tokens
}

fn block_comment_end(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 2;
    let mut depth = 1;
    while index < bytes.len() && depth > 0 {
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
            depth += 1;
            index += 2;
        } else if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
            depth -= 1;
            index += 2;
        } else {
            index += 1;
        }
    }
    index
}

fn raw_string_literal(source: &str, start: usize) -> Option<(String, usize)> {
    let bytes = source.as_bytes();
    if start > 0 && is_identifier_continue(bytes[start - 1]) {
        return None;
    }
    let raw_start = if bytes[start] == b'r' {
        start
    } else if bytes[start] == b'b' && bytes.get(start + 1) == Some(&b'r') {
        start + 1
    } else {
        return None;
    };

    let mut quote = raw_start + 1;
    while quote < bytes.len() && bytes[quote] == b'#' {
        quote += 1;
    }
    if bytes.get(quote) != Some(&b'"') {
        return None;
    }
    let hashes = quote - raw_start - 1;
    let content_start = quote + 1;
    let mut index = content_start;
    while index < bytes.len() {
        if bytes[index] == b'"'
            && (0..hashes).all(|offset| bytes.get(index + 1 + offset) == Some(&b'#'))
        {
            let value = String::from_utf8_lossy(&bytes[content_start..index]).into_owned();
            return Some((value, index + 1 + hashes));
        }
        index += 1;
    }
    None
}

fn quoted_string_end(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            index = (index + 2).min(bytes.len());
        } else if bytes[index] == b'"' {
            return index + 1;
        } else {
            index += 1;
        }
    }
    index
}

fn character_literal_end(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut index = start + 1;
    if index >= bytes.len() || bytes[index] == b'\n' || bytes[index] == b'\r' {
        return None;
    }
    if bytes[index] == b'\\' {
        index += 1;
        match bytes.get(index) {
            Some(b'u') if bytes.get(index + 1) == Some(&b'{') => {
                index += 2;
                while index < bytes.len() && bytes[index] != b'}' {
                    index += 1;
                }
                if index < bytes.len() {
                    index += 1;
                }
            }
            Some(b'x') => index = (index + 3).min(bytes.len()),
            Some(_) => index += 1,
            None => return None,
        }
    } else {
        let character = source.get(index..)?.chars().next()?;
        index += character.len_utf8();
    }
    (bytes.get(index) == Some(&b'\'')).then_some(index + 1)
}

fn const_error_code_at(tokens: &[Token], index: usize) -> Option<(&str, &str)> {
    if identifier_at(tokens, index) != Some("const") {
        return None;
    }
    let name = identifier_at(tokens, index + 1)?;
    if !is_symbol(tokens, index + 2, b':') || !is_symbol(tokens, index + 3, b'&') {
        return None;
    }

    let mut type_index = index + 4;
    if is_symbol(tokens, type_index, b'\'') {
        type_index += 1;
        if identifier_at(tokens, type_index) != Some("static") {
            return None;
        }
        type_index += 1;
    }
    if identifier_at(tokens, type_index) != Some("str") || !is_symbol(tokens, type_index + 1, b'=')
    {
        return None;
    }
    let code = string_at(tokens, type_index + 2)?;
    Some((name, code))
}

fn direct_err_code_at(tokens: &[Token], index: usize) -> Option<&str> {
    if identifier_at(tokens, index) != Some("Err") || !is_symbol(tokens, index + 1, b'(') {
        return None;
    }

    if let Some(code) = string_at(tokens, index + 2) {
        if !is_error_code(code) {
            return None;
        }
        let after_literal = index + 3;
        if is_symbol(tokens, after_literal, b')') {
            return Some(code);
        }
        if is_symbol(tokens, after_literal, b'.')
            && matches!(
                identifier_at(tokens, after_literal + 1),
                Some("to_owned" | "into")
            )
            && is_symbol(tokens, after_literal + 2, b'(')
            && is_symbol(tokens, after_literal + 3, b')')
            && is_symbol(tokens, after_literal + 4, b')')
        {
            return Some(code);
        }
        return None;
    }

    if identifier_at(tokens, index + 2) == Some("String")
        && is_symbol(tokens, index + 3, b':')
        && is_symbol(tokens, index + 4, b':')
        && identifier_at(tokens, index + 5) == Some("from")
        && is_symbol(tokens, index + 6, b'(')
    {
        let code = string_at(tokens, index + 7)?;
        if is_error_code(code)
            && is_symbol(tokens, index + 8, b')')
            && is_symbol(tokens, index + 9, b')')
        {
            return Some(code);
        }
    }
    None
}

fn identifier_at(tokens: &[Token], index: usize) -> Option<&str> {
    match &tokens.get(index)?.kind {
        TokenKind::Identifier(identifier) => Some(identifier),
        _ => None,
    }
}

fn string_at(tokens: &[Token], index: usize) -> Option<&str> {
    match &tokens.get(index)?.kind {
        TokenKind::StringLiteral(value) => Some(value),
        _ => None,
    }
}

fn is_symbol(tokens: &[Token], index: usize, symbol: u8) -> bool {
    matches!(tokens.get(index).map(|token| &token.kind), Some(TokenKind::Symbol(value)) if *value == symbol)
}

fn is_identifier_start(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphabetic()
}

fn is_identifier_continue(byte: u8) -> bool {
    is_identifier_start(byte) || byte.is_ascii_digit()
}

fn is_error_code(value: &str) -> bool {
    let bytes = value.as_bytes();
    (4..=64).contains(&bytes.len())
        && bytes[0].is_ascii_uppercase()
        && bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || *byte == b'_')
}

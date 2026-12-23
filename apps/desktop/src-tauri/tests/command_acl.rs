//! Source-level characterization of Tauri app-command ACL and window-label guards.
//!
//! Registry evidence (versions pinned by Cargo.lock): `tauri-2.12.5/src/webview/mod.rs:2076-2084`
//! says, "Check ACL on plugin commands, when the app defined its ACL manifest, or when the request
//! comes from a non-local (remote) origin." `tauri-build-2.7.4/src/lib.rs:634-635` has `build()`
//! call `try_build(Attributes::default())`; its default `AppManifest` has no commands
//! (`tauri-build-2.7.4/src/acl.rs:90-105`), and `src/acl.rs:421-425` inserts the app ACL manifest
//! only when it has permissions. `src/acl.rs:304-333` also loads app permissions from `./permissions`,
//! which this crate does not have. `tauri-2.12.5/src/ipc/authority.rs:462-488` returns no ACL grant
//! for an unlisted command, but `src/webview/mod.rs:2080-2084` only rejects that result for plugin
//! commands, an app ACL manifest, or a remote origin. Thus this app's bare build does not make
//! Tauri reject local app commands based on per-window capabilities. Adding app command permissions
//! requires an owner decision and changes which windows may invoke those commands. This source test
//! does not prove runtime behavior for non-local origins or command-body checks.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const NO_CAPABILITY: &[(&str, &str)] = &[];

struct WindowBuilderSource {
    label: &'static str,
    creator_path: &'static str,
    creator_function: &'static str,
    builder_marker: &'static str,
    label_path: &'static str,
    label_function: Option<&'static str>,
    label_marker: &'static str,
}

const RUST_CREATED_WINDOWS: &[WindowBuilderSource] = &[
    WindowBuilderSource {
        label: "overlay",
        creator_path: "src/lib.rs",
        creator_function: "build_overlay_window",
        builder_marker: "spec.label",
        label_path: "src/overlay.rs",
        label_function: Some("overlay_window_spec"),
        label_marker: "label: \"overlay\"",
    },
    WindowBuilderSource {
        label: "hud",
        creator_path: "src/lib.rs",
        creator_function: "build_hud_window",
        builder_marker: "spec.label",
        label_path: "src/hud.rs",
        label_function: Some("hud_window_spec"),
        label_marker: "label: \"hud\"",
    },
    WindowBuilderSource {
        label: "timers",
        creator_path: "src/lib.rs",
        creator_function: "build_timers_window",
        builder_marker: "\"timers\"",
        label_path: "src/lib.rs",
        label_function: Some("build_timers_window"),
        label_marker: "\"timers\"",
    },
    WindowBuilderSource {
        label: "draft",
        creator_path: "src/hero_stats/host.rs",
        creator_function: "create_window",
        builder_marker: "\"draft\"",
        label_path: "src/hero_stats/host.rs",
        label_function: Some("create_window"),
        label_marker: "\"draft\"",
    },
    WindowBuilderSource {
        label: "orb",
        creator_path: "src/orb/host.rs",
        creator_function: "create_window",
        builder_marker: "ORB_LABEL",
        label_path: "src/orb/mod.rs",
        label_function: None,
        label_marker: "const ORB_LABEL: &str = \"orb\";",
    },
];

struct HelperCheck {
    path: &'static str,
    function: Option<&'static str>,
    marker: &'static str,
}

struct LabelGuardGroup {
    path: &'static str,
    commands: &'static [&'static str],
    allowed_labels: &'static [&'static str],
    body_marker: &'static str,
    helper_checks: &'static [HelperCheck],
}

const CONTROL_HELPER_CHECK: &[HelperCheck] = &[HelperCheck {
    path: "src/commands.rs",
    function: Some("require_control"),
    marker: "webview.label() == \"control\"",
}];

const LABEL_GUARDED: &[LabelGuardGroup] = &[
    LabelGuardGroup {
        path: "src/commands.rs",
        commands: &[
            "replay_library_list",
            "replay_library_pick_file",
            "replay_library_open",
            "replay_library_parse",
            "replay_library_reparse",
            "replay_library_remove",
            "replay_library_clear",
            "replay_library_pin",
            "replay_library_open_folder",
            "replay_library_watcher_state",
            "replay_library_retention_preview",
            "replay_library_retention_save",
            "analytics_provider_list",
            "analytics_provider_endpoint_set",
            "analytics_custom_endpoint_register",
            "analytics_provider_verified_set",
            "analytics_provider_models_fetch",
            "analytics_key_status",
            "analytics_key_set",
            "analytics_key_delete",
            "analytics_provider_key_status",
            "analytics_provider_key_set",
            "analytics_provider_key_delete",
            "analytics_settings_get",
            "analytics_settings_patch",
            "analytics_consent_set",
            "analytics_ledger_list",
            "analytics_notes_list",
            "analytics_note_read",
            "analytics_note_delete",
            "analytics_note_open_folder",
            "analytics_own_hero_set",
            "analytics_chat_submit",
            "analytics_chat_transcript",
            "analytics_chat_start_from_summary",
            "analytics_knowledge_get",
            "analytics_match_data_delete",
            "analytics_orphans_list",
            "analytics_lane_calibration_get",
            "analytics_lane_calibration_run",
            "analytics_lane_review_start",
            "analytics_lane_review_current",
            "analytics_lane_review_submit_blind",
            "analytics_lane_review_submit_half_blind",
            "analytics_lane_review_next",
            "analytics_lane_review_export",
            "analytics_saved_analysis_read",
            "analytics_report_generate",
            "analytics_note_save_text",
            "analytics_chat_cancel",
            "topbar_reader_setting_get",
            "topbar_reader_setting_set",
            "replay_auto_fetch_set",
            "voice_status",
            "voice_live",
            "voice_last_turn",
            "voice_set_mic_consent",
            "advice_request",
            "advice_cancel",
            "overview_nemesis_get",
            // `demo_trigger` is deliberately absent: it has no window-label guard and is gated only by
            // the demo build shape and the `KOHBOR_DEMO` environment variable (found by the lead when the
            // first draft of this table listed it and the test failed).
        ],
        allowed_labels: &["control"],
        body_marker: "require_control(&webview)",
        helper_checks: CONTROL_HELPER_CHECK,
    },
    LabelGuardGroup {
        path: "src/ptt_hotkey.rs",
        commands: &["ptt_hotkey_get", "ptt_hotkey_set"],
        allowed_labels: &["control"],
        body_marker: "crate::commands::require_control(&webview)",
        helper_checks: CONTROL_HELPER_CHECK,
    },
    LabelGuardGroup {
        path: "src/account_fake_native.rs",
        commands: &["account_fake_native"],
        allowed_labels: &["control"],
        body_marker: "window.label() != \"control\"",
        helper_checks: &[],
    },
    LabelGuardGroup {
        path: "src/post_game_replay.rs",
        commands: &["post_game_replay_summary", "post_game_replay_state"],
        allowed_labels: &["control"],
        body_marker: "webview.label() != \"control\"",
        helper_checks: &[],
    },
    LabelGuardGroup {
        path: "src/capture_host.rs",
        commands: &["draft_bar_read"],
        allowed_labels: &["control"],
        body_marker: "draft_bar_window_allowed(webview.label())",
        helper_checks: &[HelperCheck {
            path: "src/capture_host/draft_bar.rs",
            function: Some("draft_bar_window_allowed"),
            marker: "label == \"control\"",
        }],
    },
    LabelGuardGroup {
        path: "src/enemy_timers.rs",
        commands: &[
            "enemy_timers_list",
            "enemy_timers_start",
            "enemy_timers_reset",
            "enemy_timers_set_level",
        ],
        allowed_labels: &["timers"],
        body_marker: "timers_window_only(&webview)",
        helper_checks: &[
            HelperCheck {
                path: "src/enemy_timers.rs",
                function: Some("timers_window_only"),
                marker: "timers_window_allowed(webview.label())",
            },
            HelperCheck {
                path: "src/enemy_timers.rs",
                function: Some("timers_window_allowed"),
                marker: "label == \"timers\"",
            },
        ],
    },
    LabelGuardGroup {
        path: "src/orb/host.rs",
        commands: &["orb_prefs_set"],
        allowed_labels: &["control"],
        body_marker: "require_window(&window, &[\"control\"])",
        helper_checks: &[HelperCheck {
            path: "src/orb/host.rs",
            function: Some("require_window"),
            marker: "allowed.contains(&window.label())",
        }],
    },
    LabelGuardGroup {
        path: "src/orb/host.rs",
        commands: &["orb_click", "orb_panel_height"],
        allowed_labels: &["orb"],
        body_marker: "require_window(&window, &[ORB_LABEL])",
        helper_checks: &[
            HelperCheck {
                path: "src/orb/host.rs",
                function: Some("require_window"),
                marker: "allowed.contains(&window.label())",
            },
            HelperCheck {
                path: "src/orb/mod.rs",
                function: None,
                marker: "const ORB_LABEL: &str = \"orb\";",
            },
        ],
    },
    LabelGuardGroup {
        path: "src/orb/host.rs",
        commands: &["mixer_get", "mixer_set", "mixer_focus_toggle"],
        allowed_labels: &["control", "orb"],
        body_marker: "require_window(&window, &[\"control\", ORB_LABEL])",
        helper_checks: &[
            HelperCheck {
                path: "src/orb/host.rs",
                function: Some("require_window"),
                marker: "allowed.contains(&window.label())",
            },
            HelperCheck {
                path: "src/orb/mod.rs",
                function: None,
                marker: "const ORB_LABEL: &str = \"orb\";",
            },
        ],
    },
    LabelGuardGroup {
        path: "src/lab.rs",
        commands: &[
            "lab_minimap_recorder_status",
            "lab_minimap_recorder_set",
            "lab_minimap_recorder_delete",
            "lab_minimap_recorder_open_folder",
            "lab_match_recorder_status",
            "lab_match_recorder_set",
            "lab_match_recorder_open_folder",
            "lab_ui_evidence_status",
            "lab_ui_evidence_report",
            "lab_ui_evidence_set",
            "lab_ui_evidence_capture_now",
            "lab_ui_evidence_open_folder",
            "lab_ui_evidence_open_viewer",
            "lab_ui_evidence_delete_run",
        ],
        allowed_labels: &["control"],
        body_marker: "require_control_window(&window)",
        helper_checks: &[HelperCheck {
            path: "src/lab.rs",
            function: Some("require_control_window"),
            marker: "window.label() == \"control\"",
        }],
    },
    LabelGuardGroup {
        path: "src/commands.rs",
        commands: &["hero_benchmarks_state_get", "hero_benchmarks_get"],
        allowed_labels: &["control"],
        body_marker: "webview.label() != \"control\"",
        helper_checks: &[],
    },
    LabelGuardGroup {
        path: "src/commands.rs",
        commands: &["draft_stats_prefs_get"],
        allowed_labels: &["control"],
        body_marker: "prefs_get(webview.label())",
        helper_checks: &[
            HelperCheck {
                path: "src/hero_stats/host.rs",
                function: Some("prefs_get"),
                marker: "control_window_allowed(window_label)",
            },
            HelperCheck {
                path: "src/hero_stats/host.rs",
                function: Some("control_window_allowed"),
                marker: "label == \"control\"",
            },
        ],
    },
    LabelGuardGroup {
        path: "src/commands.rs",
        commands: &[
            "draft_stats_prefs_set",
            "hero_benchmarks_set",
            "hero_benchmarks_bracket_set",
        ],
        allowed_labels: &["control"],
        body_marker: "webview.label(),",
        helper_checks: &[
            HelperCheck {
                path: "src/hero_stats/host.rs",
                function: Some("prefs_set"),
                marker: "control_window_allowed(window_label)",
            },
            HelperCheck {
                path: "src/hero_stats/host.rs",
                function: Some("control_window_allowed"),
                marker: "label == \"control\"",
            },
        ],
    },
    LabelGuardGroup {
        path: "src/commands.rs",
        commands: &["draft_stats_retry"],
        allowed_labels: &["control"],
        body_marker: "retry(webview.label())",
        helper_checks: &[
            HelperCheck {
                path: "src/hero_stats/host.rs",
                function: Some("retry(&self, window_label"),
                marker: "control_window_allowed(window_label)",
            },
            HelperCheck {
                path: "src/hero_stats/host.rs",
                function: Some("control_window_allowed"),
                marker: "label == \"control\"",
            },
        ],
    },
    LabelGuardGroup {
        path: "src/commands.rs",
        commands: &["draft_column_view"],
        allowed_labels: &["control"],
        body_marker: "view(webview.label())",
        helper_checks: &[
            HelperCheck {
                path: "src/hero_stats/host.rs",
                function: Some("view"),
                marker: "control_window_allowed(window_label)",
            },
            HelperCheck {
                path: "src/hero_stats/host.rs",
                function: Some("control_window_allowed"),
                marker: "label == \"control\"",
            },
        ],
    },
];

#[test]
fn app_commands_are_not_gated_by_capabilities_today() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    let config: serde_json::Value =
        serde_json::from_str(&read_source(&manifest_dir, "tauri.conf.json"))
            .expect("tauri.conf.json must be valid JSON");
    let declared_windows = config["app"]["windows"]
        .as_array()
        .expect("tauri.conf.json must declare app windows");
    let mut app_windows = BTreeSet::new();
    for window in declared_windows {
        let label = window["label"]
            .as_str()
            .expect("each configured window must have a label");
        assert!(
            app_windows.insert(label.to_owned()),
            "duplicate window {label}"
        );
    }

    let mut rust_files = Vec::new();
    collect_rust_files(&manifest_dir.join("src"), &mut rust_files);
    rust_files.sort();
    let builder_count = rust_files
        .iter()
        .map(|path| {
            fs::read_to_string(path)
                .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
                .matches("WebviewWindowBuilder::new(")
                .count()
        })
        .sum::<usize>();
    assert_eq!(
        builder_count,
        RUST_CREATED_WINDOWS.len(),
        "a new WebviewWindowBuilder site needs an explicit window-label source here"
    );

    for builder in RUST_CREATED_WINDOWS {
        let creator_source = read_source(&manifest_dir, builder.creator_path);
        let creator = rust_function_body(&creator_source, builder.creator_function);
        assert!(
            creator.contains("WebviewWindowBuilder::new(")
                && creator.contains(builder.builder_marker),
            "window {} must still be created by {} with label evidence {}",
            builder.label,
            builder.creator_function,
            builder.builder_marker
        );

        let label_source = read_source(&manifest_dir, builder.label_path);
        let label_evidence = match builder.label_function {
            Some(function) => rust_function_body(&label_source, function).to_owned(),
            None => label_source,
        };
        assert!(
            label_evidence.contains(builder.label_marker),
            "window {} label source changed: expected {}",
            builder.label,
            builder.label_marker
        );
        assert!(
            app_windows.insert(builder.label.to_owned()),
            "window {} is declared or created more than once",
            builder.label
        );
    }

    let capability_dir = manifest_dir.join("capabilities");
    let mut capability_windows = BTreeSet::new();
    let mut capability_files = Vec::new();
    for entry in fs::read_dir(&capability_dir)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", capability_dir.display()))
    {
        let path = entry
            .expect("failed to read capability directory entry")
            .path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        capability_files.push(path);
    }
    capability_files.sort();
    for path in capability_files {
        let capability: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display())),
        )
        .unwrap_or_else(|error| panic!("invalid capability JSON at {}: {error}", path.display()));
        let windows = capability["windows"]
            .as_array()
            .unwrap_or_else(|| panic!("{} must have a windows array", path.display()));
        for window in windows {
            let label = window
                .as_str()
                .unwrap_or_else(|| panic!("{} contains a non-string window label", path.display()));
            assert!(
                app_windows.contains(label),
                "{} names {label}, but the app does not create or declare that window",
                path.display()
            );
            capability_windows.insert(label.to_owned());
        }
    }

    let no_capability: Vec<_> = NO_CAPABILITY.to_vec();
    for (label, reason) in &no_capability {
        assert!(
            !reason.trim().is_empty() && !reason.contains('\n'),
            "NO_CAPABILITY entry {label} needs a one-line verified reason"
        );
        assert!(
            app_windows.contains(*label),
            "NO_CAPABILITY entry {label} is not a current app window"
        );
        assert!(
            !capability_windows.contains(*label),
            "NO_CAPABILITY entry {label} already has a capability"
        );
    }
    for label in &app_windows {
        assert!(
            capability_windows.contains(label)
                || no_capability
                    .iter()
                    .any(|(item, _)| *item == label.as_str()),
            "app window {label} needs a capability file or a verified NO_CAPABILITY reason"
        );
    }

    for group in LABEL_GUARDED {
        assert!(
            !group.allowed_labels.is_empty(),
            "label-guarded commands need at least one allowed label"
        );
        let source = read_source(&manifest_dir, group.path);
        for command in group.commands {
            let body = rust_function_body(&source, command);
            assert!(
                body.contains(group.body_marker),
                "{}::{} must keep its window-label guard {}",
                group.path,
                command,
                group.body_marker
            );
        }
        for helper in group.helper_checks {
            let source = read_source(&manifest_dir, helper.path);
            let evidence = match helper.function {
                Some(function) => rust_function_body(&source, function).to_owned(),
                None => source,
            };
            assert!(
                evidence.contains(helper.marker),
                "{}{} must keep label-check evidence {}",
                helper.path,
                helper
                    .function
                    .map(|name| format!("::{name}"))
                    .unwrap_or_default(),
                helper.marker
            );
        }
        for label in group.allowed_labels {
            assert!(
                group.body_marker.contains(*label)
                    || group
                        .helper_checks
                        .iter()
                        .any(|helper| helper.marker.contains(*label)),
                "{} has no source evidence for allowed label {label}",
                group.path
            );
        }
    }

    let build_script = read_source(&manifest_dir, "build.rs");
    assert!(
        !manifest_dir.join("permissions").exists(),
        "an app permissions directory can create an ACL manifest and must be reviewed"
    );
    assert!(
        build_script.contains("tauri_build::build();"),
        "the build script no longer calls the bare Tauri build helper"
    );
    assert!(
        !build_script.contains("tauri_build::AppManifest")
            && !build_script.contains("tauri_build::Attributes")
            && !build_script.contains(".app_manifest("),
        "an app ACL manifest would change per-window access to app commands and needs an owner decision"
    );
}

fn read_source(manifest_dir: &Path, relative_path: &str) -> String {
    let path = manifest_dir.join(relative_path);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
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
        {
            files.push(path);
        }
    }
}

fn rust_function_body<'a>(source: &'a str, name: &str) -> &'a str {
    let chars = mask_non_code(source);
    let masked: String = chars.iter().collect();
    // A name that already contains `(` is a signature prefix (`retry(&self, window_label`), used when the
    // same function name is defined more than once in one file.
    let marker = if name.contains('(') {
        format!("fn {name}")
    } else {
        format!("fn {name}(")
    };
    let marker_byte = masked
        .find(&marker)
        .unwrap_or_else(|| panic!("missing Rust function {name}"));
    let marker_char = masked[..marker_byte].chars().count();
    let open = chars
        .iter()
        .enumerate()
        .skip(marker_char)
        .find_map(|(index, character)| (*character == '{').then_some(index))
        .unwrap_or_else(|| panic!("function {name} has no body"));
    let close = matching_delimiter(&chars, open, '{', '}')
        .unwrap_or_else(|| panic!("function {name} has an unclosed body"));
    let start_byte = byte_offset_for_char(source, open);
    let end_byte = byte_offset_for_char(source, close + 1);
    &source[start_byte..end_byte]
}

fn matching_delimiter(source: &[char], start: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0;
    for (index, character) in source.iter().enumerate().skip(start) {
        if *character == open {
            depth += 1;
        } else if *character == close {
            depth -= 1;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

fn byte_offset_for_char(source: &str, index: usize) -> usize {
    source
        .char_indices()
        .nth(index)
        .map(|(byte, _)| byte)
        .unwrap_or(source.len())
}

fn mask_non_code(source: &str) -> Vec<char> {
    let chars: Vec<char> = source.chars().collect();
    let mut masked = chars.clone();
    let mut index = 0;

    while index < chars.len() {
        if chars[index] == '/' && chars.get(index + 1) == Some(&'/') {
            let mut end = index + 2;
            while end < chars.len() && chars[end] != '\n' {
                end += 1;
            }
            blank_non_newlines(&mut masked, index, end);
            index = end;
            continue;
        }
        if chars[index] == '/' && chars.get(index + 1) == Some(&'*') {
            let mut end = index + 2;
            let mut depth = 1;
            while end < chars.len() && depth > 0 {
                if chars[end] == '/' && chars.get(end + 1) == Some(&'*') {
                    depth += 1;
                    end += 2;
                } else if chars[end] == '*' && chars.get(end + 1) == Some(&'/') {
                    depth -= 1;
                    end += 2;
                } else {
                    end += 1;
                }
            }
            blank_non_newlines(&mut masked, index, end);
            index = end;
            continue;
        }
        if let Some(end) = raw_string_end(&chars, index) {
            blank_non_newlines(&mut masked, index, end);
            index = end;
            continue;
        }
        if chars[index] == '"' {
            let end = quoted_string_end(&chars, index);
            blank_non_newlines(&mut masked, index, end);
            index = end;
            continue;
        }
        if chars[index] == '\'' {
            if let Some(end) = character_literal_end(&chars, index) {
                blank_non_newlines(&mut masked, index, end);
                index = end;
                continue;
            }
        }
        index += 1;
    }
    masked
}

fn raw_string_end(source: &[char], start: usize) -> Option<usize> {
    if start > 0 && (source[start - 1] == '_' || source[start - 1].is_alphanumeric()) {
        return None;
    }
    let raw_start = if source[start] == 'r' {
        start
    } else if source[start] == 'b' && source.get(start + 1) == Some(&'r') {
        start + 1
    } else {
        return None;
    };

    let mut quote = raw_start + 1;
    while quote < source.len() && source[quote] == '#' {
        quote += 1;
    }
    if source.get(quote) != Some(&'"') {
        return None;
    }
    let hashes = quote - raw_start - 1;
    let mut end = quote + 1;
    while end < source.len() {
        if source[end] == '"'
            && (0..hashes).all(|offset| source.get(end + 1 + offset) == Some(&'#'))
        {
            return Some(end + 1 + hashes);
        }
        end += 1;
    }
    Some(source.len())
}

fn quoted_string_end(source: &[char], start: usize) -> usize {
    let mut end = start + 1;
    while end < source.len() {
        if source[end] == '\\' {
            end = (end + 2).min(source.len());
        } else if source[end] == '"' {
            return end + 1;
        } else {
            end += 1;
        }
    }
    end
}

fn character_literal_end(source: &[char], start: usize) -> Option<usize> {
    let mut end = start + 1;
    if source.get(end) == Some(&'\\') {
        end += 1;
        match source.get(end) {
            Some('u') if source.get(end + 1) == Some(&'{') => {
                end += 2;
                while end < source.len() && source[end] != '}' {
                    end += 1;
                }
                if end < source.len() {
                    end += 1;
                }
            }
            Some('x') => end = (end + 3).min(source.len()),
            Some(_) => end += 1,
            None => return None,
        }
    } else if end < source.len() {
        end += 1;
    }
    (source.get(end) == Some(&'\'')).then_some(end + 1)
}

fn blank_non_newlines(source: &mut [char], start: usize, end: usize) {
    for character in &mut source[start..end] {
        if *character != '\n' && *character != '\r' {
            *character = ' ';
        }
    }
}

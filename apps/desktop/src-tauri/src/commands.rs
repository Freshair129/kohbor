//! Tauri command and protocol adapters. The behavior behind each command lives
//! in the Tauri-independent host and media-service layers.

use crate::audio_prefs::{AudioPrefs, AudioPrefsService};
use crate::command_error::{CommandError, CommandResult};
use crate::gsi_facts::{self, GsiSetupFacts};
use crate::hotkeys::{StartFailure, VolumeStep};
use crate::intake::lock;
use crate::{settings, status, AppState};
use serde_json::{json, Map, Value};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{Emitter as TauriEmitter, Manager};

#[tauri::command]
pub(crate) fn replay_library_list(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    state: tauri::State<'_, AppState>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    let replay_list = library.list().map_err(str::to_owned)?;
    let mut list = serde_json::to_value(&replay_list)
        .map_err(|_| "library_serialization_failed".to_owned())?;
    let history = state.match_history.entries();
    let own_account_id = state.runtime.current_own_account_id();
    if let Some(rows) = list.get_mut("matches").and_then(Value::as_array_mut) {
        for (row, replay) in rows.iter_mut().zip(&replay_list.matches) {
            let match_id = replay.match_id.as_str();
            // The install-keyed hash is used for cross-view correlation; match_id stays the
            // local replay-library key and is not displayed by the renderer.
            let match_key = analytics.store().match_key(match_id).ok();
            let local = match_key
                .as_deref()
                .and_then(|key| history.iter().find(|entry| entry.match_key == key));
            row["match_key"] = match_key.map_or(Value::Null, Value::String);
            if let Some(entry) = local {
                row["own_hero"] = entry.hero.clone().map_or(Value::Null, Value::String);
                row["bundle_identity"] = Value::Null;
                row["local_history"] = json!({
                    "result": entry.result.map(|result| match result { crate::match_history::MatchResult::Win => "win", crate::match_history::MatchResult::Loss => "loss" }),
                    "kills": entry.kills,
                    "deaths": entry.deaths,
                    "assists": entry.assists,
                    "ended_at_unix_s": entry.ended_at
                });
            } else {
                row["own_hero"] = analytics
                    .store()
                    .own_hero(match_id)
                    .map_or(Value::Null, Value::String);
                row["local_history"] = Value::Null;
                let identity = own_account_id
                    .filter(|_| replay.status == crate::replay_library::ReplayStatus::Ready)
                    .zip(library.open_bundle(match_id).ok())
                    .map(|(account_id, bundle)| {
                        derive_replay_bundle_identity(&bundle.match_data, account_id)
                    })
                    .unwrap_or(Value::Null);
                row["bundle_identity"] = identity;
            }
        }
    }
    Ok(list)
}

fn derive_replay_bundle_identity(match_data: &Value, own_account_id: u32) -> Value {
    let Some(hero) = match_data
        .get("heroes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|hero| {
            hero.get("account_id").and_then(Value::as_u64) == Some(u64::from(own_account_id))
        })
    else {
        return Value::Null;
    };
    let Some(hero_id) = hero
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| id.starts_with("npc_dota_hero_"))
    else {
        return Value::Null;
    };
    let result = match (
        hero.get("team").and_then(Value::as_i64),
        match_data.pointer("/meta/winner").and_then(Value::as_str),
    ) {
        (Some(2), Some("radiant")) | (Some(3), Some("dire")) => Some("win"),
        (Some(2), Some("dire")) | (Some(3), Some("radiant")) => Some("loss"),
        _ => None,
    };
    json!({ "own_hero": hero_id, "result": result })
}

#[cfg(test)]
mod replay_bundle_identity_tests {
    use super::derive_replay_bundle_identity;
    use serde_json::{json, Value};

    #[test]
    fn derives_only_the_matching_hero_and_never_returns_the_account_id() {
        let match_data = json!({
            "meta": { "winner": "dire" },
            "heroes": [
                { "id": "npc_dota_hero_axe", "team": 2, "account_id": 111 },
                { "id": "npc_dota_hero_lina", "team": 3, "account_id": 222 }
            ]
        });
        let identity = derive_replay_bundle_identity(&match_data, 222);
        assert_eq!(
            identity,
            json!({ "own_hero": "npc_dota_hero_lina", "result": "win" })
        );
        assert!(!identity.to_string().contains("222"));
    }

    #[test]
    fn unknown_identity_or_result_stays_null() {
        let match_data = json!({
            "meta": { "winner": null },
            "heroes": [{ "id": "npc_dota_hero_axe", "team": 2, "account_id": 111 }]
        });
        assert_eq!(
            derive_replay_bundle_identity(&match_data, 111),
            json!({ "own_hero": "npc_dota_hero_axe", "result": Value::Null })
        );
        assert_eq!(derive_replay_bundle_identity(&match_data, 222), Value::Null);
    }
}

#[tauri::command]
pub(crate) fn replay_library_pick_file(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
) -> CommandResult<Option<String>> {
    require_control(&webview)?;
    #[cfg(windows)]
    {
        replay_file_dialog::pick_dem_file()
            .map(|path| {
                path.map(|path| library.register_picked_file(std::path::PathBuf::from(path)))
            })
            .map_err(CommandError::from)
    }
    #[cfg(not(windows))]
    {
        Ok(None)
    }
}

#[cfg(windows)]
mod replay_file_dialog {
    use std::ffi::c_void;
    use windows::core::w;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST,
        SIGDN_FILESYSPATH,
    };

    struct ComApartment;

    impl Drop for ComApartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    pub(super) fn pick_dem_file() -> Result<Option<String>, String> {
        std::thread::Builder::new()
            .name("replay-file-dialog".to_owned())
            .spawn(pick_dem_file_sta)
            .map_err(|_| "file_dialog_thread_unavailable".to_owned())?
            .join()
            .map_err(|_| "file_dialog_thread_failed".to_owned())?
    }

    fn pick_dem_file_sta() -> Result<Option<String>, String> {
        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if initialized.is_err() {
            return Err("file_dialog_com_unavailable".to_owned());
        }
        let _apartment = ComApartment;
        let dialog: IFileOpenDialog =
            unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }
                .map_err(|_| "file_dialog_unavailable".to_owned())?;
        let filters = [COMDLG_FILTERSPEC {
            pszName: w!("Dota replay files"),
            pszSpec: w!("*.dem"),
        }];
        unsafe {
            dialog
                .SetFileTypes(&filters)
                .map_err(|_| "file_dialog_filter_failed".to_owned())?;
            dialog
                .SetFileTypeIndex(1)
                .map_err(|_| "file_dialog_filter_failed".to_owned())?;
            dialog
                .SetDefaultExtension(w!("dem"))
                .map_err(|_| "file_dialog_filter_failed".to_owned())?;
            dialog
                .SetOptions(FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
                .map_err(|_| "file_dialog_options_failed".to_owned())?;
        }
        if let Err(error) = unsafe { dialog.Show(None) } {
            if error.code().0 as u32 == 0x8007_04c7 {
                return Ok(None);
            }
            return Err("file_dialog_failed".to_owned());
        }
        let item = unsafe { dialog.GetResult() }
            .map_err(|_| "file_dialog_result_unavailable".to_owned())?;
        let display_name = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }
            .map_err(|_| "file_dialog_path_unavailable".to_owned())?;
        let path = unsafe { display_name.to_string() }
            .map_err(|_| "file_dialog_path_unavailable".to_owned())?;
        unsafe { CoTaskMemFree(Some(display_name.0 as *const c_void)) };
        if !path.to_ascii_lowercase().ends_with(".dem") {
            return Err("invalid_dem_extension".to_owned());
        }
        Ok(Some(path))
    }
}

#[tauri::command]
pub(crate) fn replay_library_open(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    match_id: String,
) -> CommandResult<crate::replay_library::ReplayBundle> {
    require_control(&webview)?;
    library.open_bundle(&match_id).map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn replay_library_parse(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    id_or_path: String,
) -> CommandResult<crate::replay_library::ReplayJob> {
    require_control(&webview)?;
    library.parse(&id_or_path).map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn replay_library_reparse(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    match_id: String,
) -> CommandResult<crate::replay_library::ReplayJob> {
    require_control(&webview)?;
    library.reparse(&match_id).map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn replay_library_remove(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    match_id: String,
) -> CommandResult<()> {
    require_control(&webview)?;
    library.remove(&match_id).map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn replay_library_clear(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
) -> CommandResult<()> {
    require_control(&webview)?;
    library.clear().map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn replay_library_pin(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    match_id: String,
    pinned: bool,
) -> CommandResult<()> {
    require_control(&webview)?;
    library
        .set_pinned(&match_id, pinned)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn replay_library_open_folder(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    match_id: String,
) -> CommandResult<()> {
    require_control(&webview)?;
    let folder = library.bundle_folder(&match_id).map_err(str::to_owned)?;
    open_local_folder(&folder).map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn replay_library_watcher_state(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
) -> CommandResult<crate::replay_library::ReplayWatcherState> {
    require_control(&webview)?;
    Ok(library.watcher_state())
}

#[tauri::command]
pub(crate) fn replay_library_retention_preview(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    keep_newest: usize,
    max_bytes: u64,
) -> CommandResult<Value> {
    require_control(&webview)?;
    let evicted_matches = library
        .preview_retention(crate::replay_library::ReplayLibraryLimits {
            max_matches: keep_newest,
            max_bytes,
        })
        .map_err(str::to_owned)?;
    Ok(json!({ "evicted_matches": evicted_matches }))
}

#[tauri::command]
pub(crate) fn replay_library_retention_save(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    keep_newest: usize,
    max_bytes: u64,
    expected_evictions: usize,
) -> CommandResult<crate::analytics::AnalyticsPreferences> {
    require_control(&webview)?;
    let limits = crate::replay_library::ReplayLibraryLimits {
        max_matches: keep_newest,
        max_bytes,
    };
    let actual = library.preview_retention(limits).map_err(str::to_owned)?;
    if actual != expected_evictions {
        return Err("retention_preview_stale".into());
    }
    let old = analytics.preferences().map_err(str::to_owned)?;
    let next = analytics
        .patch_preferences(&json!({ "keep_newest": keep_newest, "max_bytes": max_bytes }))
        .map_err(str::to_owned)?;
    if let Err(error) = library.set_limits_previewed(limits, expected_evictions) {
        if analytics.store().write_preferences(&old).is_err() {
            crate::log_warn!(
                "replay",
                "retention_prefs_rollback_failed",
                "replay retention preferences rollback failed",
                code = "ANALYTICS_PREFS_ROLLBACK_FAILED"
            );
        }
        return Err(error.into());
    }
    Ok(next)
}

pub(crate) fn require_control(webview: &tauri::Webview) -> CommandResult<()> {
    if webview.label() == "control" {
        Ok(())
    } else {
        Err("window_not_allowed".into())
    }
}

fn open_local_folder(path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|_| "folder_open_failed".to_owned())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("folder_open_unavailable".to_owned())
    }
}

#[tauri::command]
pub(crate) fn analytics_provider_list(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    let settings = analytics.preferences().map_err(str::to_owned)?;
    let mut providers = Vec::new();
    let mut untested_count = 0_usize;
    for spec in crate::analytics::providers::registry::PROVIDERS {
        if spec.id == "custom" {
            continue;
        }
        let verified = settings.verified_providers.contains_key(spec.id) || spec.verified;
        if !verified {
            untested_count += 1;
        }
        if !verified && !settings.show_untested {
            continue;
        }
        let endpoint = analytics.store().provider_endpoint(spec.id, &settings).ok();
        let loopback = endpoint
            .as_ref()
            .is_some_and(|endpoint| endpoint.is_loopback());
        providers.push(serde_json::json!({
            "id":spec.id,"label":spec.label,"verified":verified,"selected":settings.provider == spec.id,
            "endpoint":endpoint.map(|endpoint| endpoint.origin()),"loopback":loopback,"requires_key":!loopback,
            "endpoint_kind":format!("{:?}",spec.kind).to_ascii_lowercase(),
            "configured_endpoint":settings.provider_endpoints.get(spec.id).cloned().unwrap_or_else(|| spec.default_endpoint.to_owned()),
            "models":crate::analytics::providers::registry::known_models(spec.id),"model_list_fetch":spec.id != "anthropic",
        }));
    }
    for (provider, raw_endpoint) in &settings.provider_endpoints {
        if !provider.starts_with("custom-") {
            continue;
        }
        let verified = settings.verified_providers.contains_key(provider);
        if !verified {
            untested_count += 1;
        }
        if !verified && !settings.show_untested {
            continue;
        }
        let endpoint = analytics
            .store()
            .provider_endpoint(provider, &settings)
            .ok();
        let loopback = endpoint
            .as_ref()
            .is_some_and(|endpoint| endpoint.is_loopback());
        providers.push(serde_json::json!({
            "id":provider,"label":"OpenAI-compatible custom endpoint","verified":verified,"selected":settings.provider == *provider,
            "endpoint":endpoint.map(|endpoint| endpoint.origin()),"loopback":loopback,"requires_key":!loopback,
            "models":[],"model_list_fetch":true,"endpoint_kind":"user","configured_endpoint":raw_endpoint,
        }));
    }
    Ok(
        serde_json::json!({"providers":providers,"untested_count":untested_count,"show_untested":settings.show_untested}),
    )
}

#[tauri::command]
pub(crate) fn analytics_provider_endpoint_set(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    provider_id: String,
    endpoint: String,
) -> CommandResult<crate::analytics::AnalyticsPreferences> {
    require_control(&webview)?;
    analytics
        .set_provider_endpoint(&provider_id, &endpoint)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_custom_endpoint_register(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    endpoint: String,
) -> CommandResult<Value> {
    require_control(&webview)?;
    let (provider_id, settings) = analytics
        .register_custom_endpoint(&endpoint)
        .map_err(str::to_owned)?;
    Ok(serde_json::json!({"provider_id":provider_id,"settings":settings}))
}

#[tauri::command]
pub(crate) fn analytics_provider_verified_set(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    provider_id: String,
    evidence_sha256: String,
) -> CommandResult<crate::analytics::AnalyticsPreferences> {
    require_control(&webview)?;
    if !cfg!(any(debug_assertions, feature = "lab")) {
        return Err("verification_action_requires_developer_build".into());
    }
    analytics
        .set_provider_verified(&provider_id, &evidence_sha256)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_provider_models_fetch(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    state: tauri::State<'_, AppState>,
    provider_id: String,
) -> CommandResult<Vec<String>> {
    require_control(&webview)?;
    if (state.match_active)() {
        return Err("match_active".into());
    }
    analytics
        .fetch_models(&provider_id)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_key_status(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics.key_status().map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_key_set(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    key: String,
) -> CommandResult<()> {
    require_control(&webview)?;
    analytics.set_key(&key).map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_key_delete(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
) -> CommandResult<()> {
    require_control(&webview)?;
    analytics.delete_key().map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_provider_key_status(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    provider_id: String,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics
        .store()
        .key_status_for(&provider_id)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_provider_key_set(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    provider_id: String,
    key: String,
) -> CommandResult<()> {
    require_control(&webview)?;
    analytics
        .set_provider_key(&provider_id, &key)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_provider_key_delete(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    provider_id: String,
) -> CommandResult<()> {
    require_control(&webview)?;
    analytics
        .delete_provider_key(&provider_id)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_settings_get(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
) -> CommandResult<crate::analytics::AnalyticsPreferences> {
    require_control(&webview)?;
    analytics.preferences().map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_settings_patch(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    patch: Value,
) -> CommandResult<crate::analytics::AnalyticsPreferences> {
    require_control(&webview)?;
    let old = analytics.preferences().map_err(str::to_owned)?;
    let next = analytics.patch_preferences(&patch).map_err(str::to_owned)?;
    if old.keep_newest != next.keep_newest || old.max_bytes != next.max_bytes {
        if let Err(error) = library.set_limits(crate::replay_library::ReplayLibraryLimits {
            max_matches: next.keep_newest,
            max_bytes: next.max_bytes,
        }) {
            if analytics.store().write_preferences(&old).is_err() {
                crate::log_warn!(
                    "replay",
                    "retention_prefs_rollback_failed",
                    "replay retention preferences rollback failed",
                    code = "ANALYTICS_PREFS_ROLLBACK_FAILED"
                );
            }
            return Err(error.into());
        }
    }
    if old.auto_analyse != next.auto_analyse {
        library.set_auto_analyse(next.auto_analyse);
    }
    Ok(next)
}

#[tauri::command]
pub(crate) fn analytics_consent_set(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    consent: bool,
) -> CommandResult<crate::analytics::AnalyticsPreferences> {
    require_control(&webview)?;
    analytics.set_consent(consent).map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_ledger_list(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
) -> CommandResult<Vec<crate::analytics::LedgerRow>> {
    require_control(&webview)?;
    analytics.store().ledger().map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_notes_list(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    state: tauri::State<'_, AppState>,
    match_id: Option<String>,
) -> CommandResult<Vec<crate::analytics::NoteRow>> {
    require_control(&webview)?;
    match match_id {
        Some(match_id) => analytics
            .list_notes(
                &library,
                &match_id,
                &state.match_history.entries(),
                &state.opendota.entries(),
            )
            .map_err(CommandError::from),
        None => Ok(Vec::new()),
    }
}

#[tauri::command]
pub(crate) fn analytics_note_read(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    state: tauri::State<'_, AppState>,
    match_id: String,
    note_id: String,
) -> CommandResult<String> {
    require_control(&webview)?;
    let _ = analytics
        .list_notes(
            &library,
            &match_id,
            &state.match_history.entries(),
            &state.opendota.entries(),
        )
        .map_err(str::to_owned)?;
    analytics
        .store()
        .read_note(&match_id, &note_id)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_note_delete(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    match_id: String,
    note_id: String,
) -> CommandResult<()> {
    require_control(&webview)?;
    analytics
        .store()
        .delete_note(&match_id, &note_id)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_note_open_folder(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    match_id: String,
) -> CommandResult<()> {
    require_control(&webview)?;
    let folder = analytics
        .store()
        .open_note_folder(&match_id)
        .map_err(str::to_owned)?;
    open_local_folder(&folder).map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_own_hero_set(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    match_id: String,
    hero: String,
) -> CommandResult<String> {
    require_control(&webview)?;
    let bundle = library.open_bundle(&match_id).map_err(str::to_owned)?;
    let normalized = if hero.starts_with("npc_dota_hero_") {
        hero
    } else {
        format!("npc_dota_hero_{hero}")
    };
    let present = bundle
        .match_data
        .get("heroes")
        .and_then(Value::as_array)
        .is_some_and(|heroes| {
            heroes
                .iter()
                .any(|item| item.get("id").and_then(Value::as_str) == Some(normalized.as_str()))
        });
    if !present {
        return Err("invalid_hero".into());
    }
    analytics
        .store()
        .set_own_hero(&match_id, &normalized)
        .map_err(str::to_owned)?;
    Ok(normalized)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)] // flat argument list is the established call shape here; a params struct would change every call site
pub(crate) fn analytics_chat_submit(
    webview: tauri::Webview,
    app: tauri::AppHandle,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    state: tauri::State<'_, AppState>,
    match_id: String,
    question: String,
    selected_hero: Option<String>,
    scrubber_time_s: Option<f64>,
) -> CommandResult<String> {
    require_control(&webview)?;
    if (state.match_active)() {
        return Err("match_active".into());
    }
    let prepared = analytics
        .prepare_chat(
            &library,
            &state.match_history.entries(),
            &state.opendota.entries(),
            crate::analytics::ChatOptions {
                match_id,
                question,
                selected_hero,
                scrubber_time_s,
            },
        )
        .map_err(str::to_owned)?;
    let request_id = prepared.request_id().to_owned();
    analytics.spawn_chat(prepared, app);
    Ok(request_id)
}

#[tauri::command]
pub(crate) fn analytics_chat_transcript(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    match_id: String,
) -> CommandResult<Vec<Value>> {
    require_control(&webview)?;
    analytics
        .store()
        .chat_transcript(&match_id)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_chat_start_from_summary(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    match_id: String,
    summary: String,
) -> CommandResult<String> {
    require_control(&webview)?;
    analytics
        .start_new_chat_from_summary(&match_id, &summary)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_knowledge_get(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    state: tauri::State<'_, AppState>,
    match_id: String,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics
        .knowledge_snapshot(
            &library,
            &match_id,
            &state.match_history.entries(),
            &state.opendota.entries(),
        )
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_match_data_delete(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    match_id: Option<String>,
    orphan_key: Option<String>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    let deleted = match (match_id, orphan_key) {
        (Some(match_id), None) => analytics
            .delete_match_data_for_match(&match_id)
            .map_err(str::to_owned)?,
        (None, Some(orphan_key)) => analytics
            .delete_orphan_match_data(&orphan_key)
            .map_err(str::to_owned)?,
        _ => return Err("match_data_target_invalid".into()),
    };
    Ok(json!({"deleted":deleted}))
}

#[tauri::command]
pub(crate) fn analytics_orphans_list(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    let orphan_keys = analytics
        .orphan_analysis_keys(&library)
        .map_err(str::to_owned)?;
    Ok(json!({"orphan_keys":orphan_keys}))
}

#[tauri::command]
pub(crate) fn analytics_lane_calibration_get(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics
        .lane_calibration_report()
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_lane_calibration_run(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    state: tauri::State<'_, AppState>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics
        .run_lane_calibration(
            &library,
            &state.match_history.entries(),
            &state.opendota.entries(),
        )
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_lane_review_start(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    state: tauri::State<'_, AppState>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics
        .start_lane_coach_review(
            &library,
            &state.match_history.entries(),
            &state.opendota.entries(),
        )
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_lane_review_current(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics
        .lane_coach_review_current()
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_lane_review_submit_blind(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    tier: i32,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics
        .lane_coach_review_submit_blind(tier)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_lane_review_submit_half_blind(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    verdict: String,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics
        .lane_coach_review_submit_half_blind(&verdict)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_lane_review_next(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics
        .lane_coach_review_next()
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_lane_review_export(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics
        .lane_coach_review_export()
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_saved_analysis_read(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    match_id: String,
    id: String,
) -> CommandResult<Value> {
    require_control(&webview)?;
    analytics
        .read_saved_analysis(&match_id, &id)
        .map_err(CommandError::from)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)] // flat argument list is the established call shape here; a params struct would change every call site
pub(crate) fn analytics_report_generate(
    webview: tauri::Webview,
    app: tauri::AppHandle,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    state: tauri::State<'_, AppState>,
    match_id: String,
    selected_hero: Option<String>,
    scrubber_time_s: Option<f64>,
    regenerate: Option<bool>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    if (state.match_active)() {
        return Err("match_active".into());
    }
    let prepared = analytics
        .prepare_report(
            &library,
            &state.match_history.entries(),
            &state.opendota.entries(),
            match_id,
            selected_hero,
            scrubber_time_s,
            regenerate.unwrap_or(false),
        )
        .map_err(str::to_owned)?;
    match prepared {
        crate::analytics::ReportPreparation::Cached(report) => {
            Ok(json!({"cached":true,"report":report,"request_id":null}))
        }
        crate::analytics::ReportPreparation::Request(prepared) => {
            let request_id = prepared.request_id().to_owned();
            analytics.spawn_chat(prepared, app);
            Ok(json!({
                "cached":false,
                "request_id":request_id,
                "report":null,
                "cost_estimate_usd":null,
                "cost_reason":"provider token pricing is not verified in this build"
            }))
        }
    }
}

#[tauri::command]
pub(crate) fn analytics_note_save_text(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    match_id: String,
    title: String,
    markdown: String,
) -> CommandResult<String> {
    require_control(&webview)?;
    analytics
        .store()
        .write_note(&match_id, &title, &markdown)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn analytics_chat_cancel(
    webview: tauri::Webview,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    request_id: String,
) {
    if require_control(&webview).is_err() {
        return;
    }
    analytics.cancel(&request_id);
}

#[tauri::command]
pub(crate) fn app_version() -> Value {
    crate::version::AppVersion::current().to_json()
}

#[tauri::command]
pub(crate) fn draft_stats_prefs_get(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
) -> CommandResult<crate::hero_stats::DraftStatsPrefs> {
    state
        .hero_stats
        .prefs_get(webview.label())
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn draft_stats_prefs_set(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
    patch: Value,
) -> CommandResult<crate::hero_stats::DraftStatsPrefs> {
    state
        .hero_stats
        .prefs_set(webview.label(), patch)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn draft_stats_retry(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
) -> CommandResult<()> {
    state
        .hero_stats
        .retry(webview.label())
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn draft_column_view(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
) -> CommandResult<crate::hero_stats::DraftColumnView> {
    state
        .hero_stats
        .view(webview.label())
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn hero_benchmarks_state_get(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
    hero_key: Option<String>,
) -> CommandResult<crate::hero_stats::benchmarks::BenchmarksView> {
    if webview.label() != "control" {
        return Err("BENCHMARKS_CONTROL_WINDOW_ONLY".into());
    }
    Ok(match hero_key.as_deref() {
        Some(hero_key) => {
            let bracket = state.hero_stats.prefs_get(webview.label())?.bracket;
            state.benchmarks.cached_for_hero_key(hero_key, bracket)
        }
        None => state.benchmarks.view(),
    })
}

#[tauri::command]
pub(crate) fn hero_benchmarks_set(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> CommandResult<crate::hero_stats::benchmarks::BenchmarksView> {
    let prefs = state.hero_stats.prefs_set(
        webview.label(),
        serde_json::json!({"benchmarks_on": enabled}),
    )?;
    state
        .benchmarks
        .set_enabled(prefs.benchmarks_on)
        .map_err(CommandError::from)
}

/// Separate opt-in: let the host add the player's own saved bracket to the benchmarks request.
/// The renderer sends only this switch; the bracket itself is read from the saved preference.
#[tauri::command]
pub(crate) fn hero_benchmarks_bracket_set(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> CommandResult<crate::hero_stats::benchmarks::BenchmarksView> {
    let prefs = state.hero_stats.prefs_set(
        webview.label(),
        serde_json::json!({"benchmarks_bracket_on": enabled}),
    )?;
    state
        .benchmarks
        .set_bracket_enabled(prefs.benchmarks_bracket_on)
        .map_err(CommandError::from)
}

/// The only renderer input is the selected canonical hero key; transport receives only its numeric ID.
#[tauri::command(async)]
pub(crate) fn hero_benchmarks_get(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
    hero_key: String,
) -> CommandResult<crate::hero_stats::benchmarks::BenchmarksView> {
    if webview.label() != "control" {
        return Err("BENCHMARKS_CONTROL_WINDOW_ONLY".into());
    }
    let bracket = state.hero_stats.prefs_get(webview.label())?.bracket;
    Ok(state.benchmarks.get_for_hero(&hero_key, bracket))
}

#[tauri::command]
pub(crate) fn update_status(state: tauri::State<'_, AppState>) -> Value {
    state.updater.status(update_safety(&state))
}

/// Safe-state input for check, download and install: match phase first, then the media lease
/// (an unreadable lease counts as not safe).
fn update_safety(state: &AppState) -> crate::update::Safety {
    crate::update::Safety::resolve((state.match_active)(), state.host.media_lease_state())
}

/// Manual "check for updates": opens the GitHub latest-release page in the default browser. No
/// download, no install, no request from the app; refused while a match is pregame/live.
#[tauri::command]
pub(crate) fn update_open_release_page(state: tauri::State<'_, AppState>) -> Value {
    let match_active = (state.match_active)();
    crate::update::open_release_page_reply(match_active, open_in_default_browser)
}

/// Opens ONLY the fixed release page URL (the argument is checked against the constant), with
/// explorer.exe and no shell parsing.
fn open_in_default_browser(url: &str) -> bool {
    if url != crate::update::RELEASE_PAGE_URL {
        return false;
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(url)
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(feature = "updater")]
#[tauri::command]
pub(crate) async fn update_check(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    let safety = update_safety(&state);
    let mut reply = state.updater.check(safety).await;
    if safety.is_safe() {
        let now = update_safety(&state);
        if !now.is_safe() {
            reply = state.updater.status(now);
        }
    }
    log_update_action("update_check", &reply);
    Ok(reply)
}

#[cfg(feature = "updater")]
#[tauri::command]
pub(crate) async fn update_download(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    let safety = update_safety(&state);
    let mut reply = state.updater.download(safety).await;
    if safety.is_safe() {
        let now = update_safety(&state);
        if !now.is_safe() {
            reply = state.updater.status(now);
        }
    }
    log_update_action("update_download", &reply);
    Ok(reply)
}

/// Off the main thread: the stop steps wait for other threads, and the window must stay alive.
#[cfg(feature = "updater")]
#[tauri::command(async)]
pub(crate) fn update_install(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    confirm: bool,
) -> CommandResult<Value> {
    let stop_services = || {
        // Recheck immediately before stopping services in case the match or a media lease began
        // after the IPC call was admitted.
        if let Some(reason) = update_safety(&state).reason() {
            return Err(reason);
        }
        crate::shutdown_services(&app);
        Ok(())
    };
    let reply = state.updater.install_or_recover(
        confirm,
        update_safety(&state),
        stop_services,
        || {
            // The app's job ends its members with this process, so the installer must start
            // outside it. If Windows refuses, do not start an installer that would be killed.
            crate::containment::set_child_breakaway(true).map_err(|()| {
                crate::log_warn!(
                    "update",
                    "breakaway_refused",
                    "installer cannot outlive the app; not started"
                );
                crate::update::BACKEND_UNAVAILABLE
            })
        },
        |_| {
            // First, so that nothing else can start outside the job (CORE-002).
            if crate::containment::set_child_breakaway(false).is_err() {
                crate::log_warn!(
                    "update",
                    "breakaway_not_withdrawn",
                    "job limits could not be restored; the app closes"
                );
            }
            close_after_failed_install(&app);
        },
    );
    log_update_action("update_install", &reply);
    Ok(reply)
}

#[cfg(feature = "updater")]
fn log_update_action(action: &'static str, reply: &Value) {
    let state_after = reply
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let reason = reply
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("NONE");
    let fields = Map::from_iter([
        ("state".to_owned(), Value::String(state_after.to_owned())),
        ("reason".to_owned(), Value::String(reason.to_owned())),
    ]);
    crate::logging::emit(
        crate::logging::Level::Info,
        "update",
        action,
        "updater action completed",
        fields,
    );
}

/// The installer did not start, but every service has stopped, and the updater plugin may already
/// have hidden the windows and removed the tray icon. Say so, then quit; the player opens Kohbor
/// again when it suits them. `AppHandle::restart` does not work here: the new process would join
/// this app's job object, which ends its members with this process (`containment`).
#[cfg(feature = "updater")]
fn close_after_failed_install(app: &tauri::AppHandle) {
    crate::log_warn!(
        "update",
        "install_not_started",
        "installer did not start; the app closes"
    );
    crate::logging::flush();
    #[cfg(windows)]
    {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{
            MessageBoxW, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND,
        };
        // SAFETY: both texts are static and there is no owner window.
        unsafe {
            MessageBoxW(
                None,
                w!("ติดตั้งอัปเดตไม่สำเร็จ Kohbor จะปิดตัวลง กรุณาเปิด Kohbor ใหม่อีกครั้ง"),
                w!("Kohbor"),
                MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
            );
        }
    }
    app.exit(0);
}

fn is_reason_code(value: &str) -> bool {
    value.len() >= 3
        && value.len() <= 64
        && value.contains('_')
        && value
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

const LIBRARY_CHANGED_EVENT: &str = "media://library-changed";

/// Tells the Packs page that a pack job has ended, so that it reads the list again. Sent also
/// when the job failed: a page opened meanwhile may have given up waiting behind it.
fn announce_library_change(app: &tauri::AppHandle, install_id: Option<&str>) {
    let _ = app.emit(LIBRARY_CHANGED_EVENT, json!({ "install_id": install_id }));
}

/// The install dialog activates an installed pack at once, and the activation announces the
/// change. Announcing here too would make the page read the list behind that activation.
fn install_is_the_last_step(result: &Result<Value, String>) -> bool {
    !matches!(result, Ok(value) if value["status"] == "installed")
}

fn log_media_result(operation: &'static str, result: &Result<Value, String>) {
    match result {
        Ok(value) => {
            let status = value
                .get("status")
                .and_then(Value::as_str)
                .filter(|status| {
                    status.len() <= 32
                        && status
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                })
                .unwrap_or("ok");
            let reason = value
                .get("reason")
                .and_then(Value::as_str)
                .filter(|reason| is_reason_code(reason))
                .unwrap_or("NONE");
            if matches!(status, "rejected" | "activation_error") {
                crate::log_warn!(
                    "media",
                    "operation_result",
                    "media operation returned a failure status",
                    operation = operation,
                    status = status,
                    reason = reason
                );
            } else {
                crate::log_info!(
                    "media",
                    "operation_result",
                    "media operation completed",
                    operation = operation,
                    status = status,
                    reason = reason
                );
            }
        }
        Err(error) => {
            let code = error
                .split(|ch: char| !(ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_'))
                .find(|part| is_reason_code(part))
                .unwrap_or("MEDIA_OPERATION_FAILED");
            crate::log_warn!(
                "media",
                "operation_result",
                "media operation failed",
                operation = operation,
                code = code
            );
        }
    }
}

#[tauri::command]
pub(crate) fn log_tail(since_seq: Option<u64>, limit: Option<u32>) -> Value {
    crate::logging::tail(since_seq, limit)
}

#[tauri::command]
pub(crate) fn log_dir() -> String {
    crate::logging::log_dir()
}

#[tauri::command]
pub(crate) fn log_open_folder() -> CommandResult<()> {
    crate::logging::open_log_dir().map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn log_frontend(
    level: String,
    module: String,
    msg: String,
    fields: Option<Value>,
) -> CommandResult<bool> {
    crate::logging::validate_frontend_input(&level, &module, &msg, fields.as_ref())
        .map_err(str::to_owned)?;
    let Ok(level) = crate::logging::Level::parse(&level) else {
        // Invalid requests produce no line, so they cannot bypass the renderer
        // limiter by flooding warnings before the rate-limited facade.
        return Ok(false);
    };
    if module == "app" && msg == "first_screen" {
        crate::diag::first_screen();
    }
    let fields = match fields {
        Some(Value::Object(fields)) => fields,
        Some(Value::Null) | None => Map::new(),
        Some(value) => Map::from_iter([("value".to_owned(), value)]),
    };
    Ok(crate::logging::emit_frontend(
        level, &module, "frontend", &msg, fields,
    ))
}

#[tauri::command]
pub(crate) fn log_set_level(level: String) -> CommandResult<()> {
    crate::logging::set_level(&level).map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn runtime_get_status(state: tauri::State<'_, AppState>) -> Value {
    let revision = state.revision.fetch_add(1, Ordering::Relaxed) + 1;
    let (sample, throttled) = *lock(&state.sample);
    // Taken before `Shared` so the facts lock is never nested under it.
    let media = state.host.media_status();
    let shared = lock(&state.runtime.shared);
    status::build(&shared, &sample, throttled, revision, media)
}

#[tauri::command(async)]
pub(crate) fn own_snapshot(state: tauri::State<'_, AppState>) -> Value {
    own_snapshot_value(state.runtime.as_ref())
}

#[tauri::command(async)]
pub(crate) fn objective_read_model(state: tauri::State<'_, AppState>) -> Value {
    state.runtime.objective_read_model()
}

/// Last-seen enemy marks (UI-027). The argument is the user's setting; `false` clears the tracker.
#[tauri::command(async)]
pub(crate) fn last_seen_read_model(state: tauri::State<'_, AppState>, enabled: bool) -> Value {
    state.runtime.last_seen_read_model(enabled)
}

/// Shared read-model builder used by the command and the passive HUD.
pub(crate) fn own_snapshot_value(runtime: &crate::intake::Runtime) -> Value {
    lock(&runtime.shared).snapshot()
}

/// User action: write the owned game configuration and start listening.
/// `replace` is the separate, explicit confirmation to replace an owned file
/// that was edited outside the app.
#[tauri::command(async)]
pub(crate) fn gsi_setup(
    state: tauri::State<'_, AppState>,
    replace: Option<bool>,
) -> CommandResult<()> {
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    let _settings_guard = lock(&state.settings_gate);
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    state
        .runtime
        .setup(replace.unwrap_or(false))
        .map_err(CommandError::from)
}

/// Read-only facts for the first-use GSI setup steps. Nothing private is returned.
#[tauri::command(async)]
pub(crate) fn gsi_setup_facts(state: tauri::State<'_, AppState>) -> GsiSetupFacts {
    gsi_facts::read(&state.runtime)
}

#[tauri::command(async)]
pub(crate) fn settings_get(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    let _settings_guard = lock(&state.settings_gate);
    settings::get(&state.settings_dir).map_err(CommandError::from)
}

fn topbar_reader_setting_get_with(data_dir: &std::path::Path) -> bool {
    settings::topbar_reader_enabled(data_dir)
}

fn topbar_reader_setting_set_with(
    data_dir: &std::path::Path,
    enabled: bool,
    apply: impl FnOnce(bool),
) -> Result<bool, String> {
    let enabled = settings::set_topbar_reader_enabled(data_dir, enabled)?;
    apply(enabled);
    Ok(enabled)
}

#[tauri::command(async)]
pub(crate) fn topbar_reader_setting_get(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
) -> CommandResult<bool> {
    require_control(&webview)?;
    let _settings_guard = lock(&state.settings_gate);
    Ok(topbar_reader_setting_get_with(&state.settings_dir))
}

#[tauri::command(async)]
pub(crate) fn topbar_reader_setting_set(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> CommandResult<bool> {
    require_control(&webview)?;
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    let _settings_guard = lock(&state.settings_gate);
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    topbar_reader_setting_set_with(&state.settings_dir, enabled, |enabled| {
        state.runtime.set_topbar_reader_enabled(enabled);
        crate::capture_host::set_topbar_reader_enabled(enabled);
    })
    .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn settings_patch(
    state: tauri::State<'_, AppState>,
    request: Value,
) -> CommandResult<Value> {
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    let _settings_guard = lock(&state.settings_gate);
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    settings::patch(&state.settings_dir, &request).map_err(CommandError::from)
}

/// Persist the independent MEM-008 consent switch. Enabling is rejected until the renderer's
/// explicit disclosure step has been accepted; disabling is always available and cancels fetches.
#[tauri::command(async)]
pub(crate) fn replay_auto_fetch_set(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
    enabled: bool,
    consent_accepted: bool,
) -> CommandResult<bool> {
    require_control(&webview)?;
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    let _settings_guard = lock(&state.settings_gate);
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    let enabled = persist_replay_auto_fetch_change(
        enabled,
        || state.replay_auto_fetch.set_enabled(false),
        || settings::set_replay_auto_fetch_enabled(&state.settings_dir, enabled, consent_accepted),
    )?;
    if enabled {
        state.replay_auto_fetch.set_enabled(true);
    }
    Ok(enabled)
}

/// Persist the independent VOICE-001 microphone opt-in. Enabling is rejected until the renderer's
/// disclosure step was accepted; disabling is always available and ends a held turn so the
/// microphone closes. The worker also re-reads the setting on every press. Opens no device.
pub(crate) fn voice_set_mic_consent_with(
    data_dir: &std::path::Path,
    voice: &crate::voice::host::VoiceHost,
    enabled: bool,
    consent_accepted: bool,
) -> Result<bool, String> {
    let result = settings::set_voice_mic_consent(data_dir, enabled, consent_accepted);
    if enabled && result.is_ok() {
        voice.on_consent_granted();
    }
    if !enabled {
        // Even when the write failed: closing the microphone is the safe direction.
        voice.on_consent_revoked();
    }
    result
}

/// The closed voice status: state names only, no speech and no text.
pub(crate) fn voice_status_with(
    data_dir: &std::path::Path,
    voice: &crate::voice::host::VoiceHost,
    ptt_registered: bool,
) -> crate::voice::host::VoiceStatusReply {
    voice.status(settings::voice_mic_consent(data_dir), ptt_registered)
}

#[tauri::command(async)]
pub(crate) fn voice_status(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
) -> CommandResult<crate::voice::host::VoiceStatusReply> {
    require_control(&webview)?;
    Ok(voice_status_with(
        &state.settings_dir,
        &state.voice,
        state.ptt_hotkey.reply().registered,
    ))
}

/// The HUD's live view: state, time in state, one mic level integer, the bounded event ring and
/// the budget flags. Closed names and counters only (no speech, no text, no audio); control window
/// only. Never opens a device: it reads what the host already tracks.
pub(crate) fn voice_live_with(
    voice: &crate::voice::host::VoiceHost,
) -> crate::voice::live::VoiceLiveReply {
    voice.live()
}

#[tauri::command(async)]
pub(crate) fn voice_live(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
) -> CommandResult<crate::voice::live::VoiceLiveReply> {
    require_control(&webview)?;
    Ok(voice_live_with(&state.voice))
}

/// The last-turn panel data. A separate command on purpose: `voice_status` stays a closed set of
/// names with no text. `None` unless demo mode is on and a turn has started (open privacy
/// decision for the owner, see `voice::last_turn`). `demo` is injected so tests do not touch the
/// environment.
pub(crate) fn voice_last_turn_with(
    voice: &crate::voice::host::VoiceHost,
    demo: bool,
) -> Option<crate::voice::last_turn::LastTurn> {
    if demo {
        voice.last_turn()
    } else {
        None
    }
}

#[tauri::command(async)]
pub(crate) fn voice_last_turn(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
) -> CommandResult<Option<crate::voice::last_turn::LastTurn>> {
    require_control(&webview)?;
    Ok(voice_last_turn_with(
        &state.voice,
        crate::voice::last_turn::demo_mode(),
    ))
}

#[tauri::command(async)]
pub(crate) fn voice_set_mic_consent(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
    enabled: bool,
    consent_accepted: bool,
) -> CommandResult<bool> {
    require_control(&webview)?;
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    let _settings_guard = lock(&state.settings_gate);
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    voice_set_mic_consent_with(&state.settings_dir, &state.voice, enabled, consent_accepted)
        .map_err(CommandError::from)
}

/// ADVICE-001 manual advice. Control window only. The reply is a closed enum with text only in
/// `ready`; the question and the answer are never logged. `question` null or blank asks the fixed
/// default question; longer than MAX_ADVICE_REQUEST_CHARS is refused (owner decision pending).
#[tauri::command(async)]
pub(crate) fn advice_request(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
    question: Option<String>,
) -> CommandResult<crate::voice::manual_advice::AdviceReply> {
    require_control(&webview)?;
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    Ok(state.advice.request(question.as_deref()))
}

/// Cancel the pending manual advice request, if any. Control window only; never waits.
#[tauri::command(async)]
pub(crate) fn advice_cancel(
    webview: tauri::Webview,
    state: tauri::State<'_, AppState>,
) -> CommandResult<()> {
    require_control(&webview)?;
    state.advice.cancel();
    Ok(())
}

fn persist_replay_auto_fetch_change(
    enabled: bool,
    revoke: impl FnOnce(),
    persist: impl FnOnce() -> Result<bool, String>,
) -> Result<bool, String> {
    if !enabled {
        revoke();
    }
    persist()
}

#[tauri::command]
pub(crate) fn objective_prefs_get(state: tauri::State<'_, AppState>) -> Value {
    state.objectives.prefs.current().to_value()
}

#[tauri::command]
pub(crate) fn objective_prefs_patch(
    state: tauri::State<'_, AppState>,
    request: Value,
) -> CommandResult<Value> {
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    state
        .objectives
        .prefs
        .patch(&request)
        .map_err(CommandError::from)
}

fn layout_viewport(app: &tauri::AppHandle<tauri::Wry>) -> crate::layout::LayoutViewport {
    app.get_webview_window("hud")
        .map(|window| crate::layout::LayoutViewport::from_window(&window))
        .unwrap_or_default()
}

#[tauri::command]
pub(crate) fn layout_get(
    app: tauri::AppHandle<tauri::Wry>,
    state: tauri::State<'_, AppState>,
) -> Value {
    state.layout.get(layout_viewport(&app))
}

#[tauri::command]
pub(crate) fn layout_patch(
    app: tauri::AppHandle<tauri::Wry>,
    state: tauri::State<'_, AppState>,
    request: Value,
) -> CommandResult<Value> {
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    state
        .layout
        .patch(&request, layout_viewport(&app))
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn layout_reset(
    app: tauri::AppHandle<tauri::Wry>,
    state: tauri::State<'_, AppState>,
) -> CommandResult<Value> {
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    state
        .layout
        .reset(layout_viewport(&app))
        .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_inspect(
    state: tauri::State<'_, AppState>,
    source_path: String,
) -> CommandResult<Value> {
    let result = state.host.commands.media_inspect(&source_path);
    log_media_result("inspect", &result);
    result.map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_package_summary(
    state: tauri::State<'_, AppState>,
    source_path: String,
) -> CommandResult<Value> {
    let result = state.host.commands.media_package_summary(&source_path);
    log_media_result("package_summary", &result);
    result.map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn media_package_size_limit() -> u64 {
    kohbor_pack::Limits::default().container_bytes
}

#[tauri::command(async)]
pub(crate) fn media_package_summary_bytes(
    state: tauri::State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> CommandResult<Value> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("SOURCE_INVALID".into());
    };
    let result = state.host.commands.media_package_bytes(bytes, None);
    log_media_result("package_summary_bytes", &result);
    result.map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_install_bytes(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> CommandResult<Value> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("SOURCE_INVALID".into());
    };
    let header = |name: &'static str| {
        request
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
            .ok_or_else(|| "SOURCE_INVALID".to_owned())
    };
    let identity = (
        header("x-kohbor-request-id")?,
        header("x-kohbor-container-sha256")?,
    );
    let result = state
        .host
        .commands
        .media_package_bytes(bytes, Some(identity));
    log_media_result("install_bytes", &result);
    if install_is_the_last_step(&result) {
        announce_library_change(&app, None);
    }
    result.map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_install(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    request: Value,
) -> CommandResult<Value> {
    let result = state.host.commands.media_install(&request);
    log_media_result("install", &result);
    if install_is_the_last_step(&result) {
        announce_library_change(&app, None);
    }
    result.map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_activate(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    request_id: String,
    install_id: String,
    policy: String,
) -> CommandResult<Value> {
    let result = state
        .host
        .commands
        .media_activate(&request_id, &install_id, &policy);
    log_media_result("activate", &result);
    announce_library_change(&app, Some(&install_id));
    result.map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_uninstall(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    install_id: String,
) -> CommandResult<Value> {
    let result = state.host.commands.media_uninstall(&install_id);
    log_media_result("uninstall", &result);
    announce_library_change(&app, Some(&install_id));
    result.map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_cancel_pending_activation(
    state: tauri::State<'_, AppState>,
    install_id: String,
) -> CommandResult<Value> {
    let result = state
        .host
        .commands
        .media_cancel_pending_activation(&install_id);
    log_media_result("cancel_pending_activation", &result);
    result.map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_loadout_get(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    state
        .host
        .commands
        .media_loadout()
        .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_loadout_set(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    request: Value,
) -> CommandResult<Value> {
    let result = state.host.commands.media_set_loadout(&request);
    log_media_result("loadout_set", &result);
    announce_library_change(&app, None);
    result.map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_loadout_cancel(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    state
        .host
        .commands
        .media_cancel_loadout()
        .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_list(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    state.host.commands.media_list().map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_pack_summaries(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    state
        .host
        .commands
        .media_pack_summaries()
        .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_cabinet(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    state
        .host
        .commands
        .media_cabinet()
        .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_event_map(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    state
        .host
        .commands
        .media_event_map()
        .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_installed_event_map(
    state: tauri::State<'_, AppState>,
    install_id: String,
) -> CommandResult<Value> {
    state
        .host
        .commands
        .media_installed_event_map(&install_id)
        .map_err(CommandError::from)
}

#[derive(Clone, Default)]
pub(crate) struct AuditionTracker {
    sequence: Arc<std::sync::atomic::AtomicU64>,
    active: Arc<std::sync::Mutex<Option<PendingAudition>>>,
    last_request: Arc<std::sync::Mutex<Option<Instant>>>,
}

struct PendingAudition {
    ticket: u64,
    playback_id: Option<String>,
    early_visual: Option<crate::overlay::VideoDiagnostic>,
    sender: Sender<AuditionSignal>,
}

#[derive(Debug, Clone)]
enum AuditionSignal {
    Started {
        playback_id: String,
        has_visual: bool,
    },
    Ended {
        playback_id: String,
        reason: String,
    },
    Visual(crate::overlay::VideoDiagnostic),
}

#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
pub(crate) struct MediaAuditionResult {
    audio_started: bool,
    audio_ended: bool,
    audio_end_reason: Option<String>,
    visual_status: &'static str,
    visual_reason: Option<String>,
    video_error_code: Option<u8>,
}

struct AuditionWait {
    ticket: u64,
    receiver: Receiver<AuditionSignal>,
}

impl AuditionTracker {
    fn begin(&self) -> Result<AuditionWait, String> {
        const MIN_AUDITION_INTERVAL: Duration = Duration::from_millis(750);
        let (sender, receiver) = mpsc::channel();
        let mut active = crate::intake::lock(&self.active);
        if active.is_some() {
            return Err("AUDITION_BUSY".to_owned());
        }
        let now = Instant::now();
        let mut last_request = crate::intake::lock(&self.last_request);
        if last_request
            .is_some_and(|last| now.saturating_duration_since(last) < MIN_AUDITION_INTERVAL)
        {
            return Err("AUDITION_RATE_LIMITED".to_owned());
        }
        *last_request = Some(now);
        drop(last_request);
        let ticket = self
            .sequence
            .fetch_add(1, Ordering::Relaxed)
            .saturating_add(1);
        *active = Some(PendingAudition {
            ticket,
            playback_id: None,
            early_visual: None,
            sender,
        });
        Ok(AuditionWait { ticket, receiver })
    }

    fn finish(&self, ticket: u64) {
        let mut active = crate::intake::lock(&self.active);
        if active
            .as_ref()
            .is_some_and(|pending| pending.ticket == ticket)
        {
            *active = None;
        }
    }

    pub(crate) fn observe_playback(&self, payload: &Value) {
        let Some(object) = payload.as_object() else {
            return;
        };
        let kind = object.get("kind").and_then(Value::as_str);
        if kind == Some("started")
            && object.get("event_type").and_then(Value::as_str) != Some("audition")
        {
            return;
        }
        let Some(playback_id) = object.get("playback_id").and_then(Value::as_str) else {
            return;
        };
        if !valid_audition_playback_id(playback_id) {
            return;
        }

        let mut active = crate::intake::lock(&self.active);
        let Some(pending) = active.as_mut() else {
            return;
        };
        match kind {
            Some("started") => {
                if pending.playback_id.is_some() {
                    return;
                }
                let Some(has_visual) = object.get("visual_url").map(|url| !url.is_null()) else {
                    return;
                };
                pending.playback_id = Some(playback_id.to_owned());
                let _ = pending.sender.send(AuditionSignal::Started {
                    playback_id: playback_id.to_owned(),
                    has_visual,
                });
                if let Some(visual) = pending.early_visual.take() {
                    if visual.playback_id == playback_id {
                        let _ = pending.sender.send(AuditionSignal::Visual(visual));
                    }
                }
            }
            Some("ended") if pending.playback_id.as_deref() == Some(playback_id) => {
                let Some(reason) = object.get("reason").and_then(Value::as_str) else {
                    return;
                };
                if !valid_audition_reason(reason) {
                    return;
                }
                let _ = pending.sender.send(AuditionSignal::Ended {
                    playback_id: playback_id.to_owned(),
                    reason: reason.to_owned(),
                });
            }
            _ => {}
        }
    }

    pub(crate) fn observe_visual(&self, visual: crate::overlay::VideoDiagnostic) {
        let mut active = crate::intake::lock(&self.active);
        let Some(pending) = active.as_mut() else {
            return;
        };
        match pending.playback_id.as_deref() {
            Some(playback_id) if playback_id == visual.playback_id => {
                let _ = pending.sender.send(AuditionSignal::Visual(visual));
            }
            None => pending.early_visual = Some(visual),
            _ => {}
        }
    }
}

fn valid_audition_playback_id(value: &str) -> bool {
    let Some(digits) = value.strip_prefix("pb_") else {
        return false;
    };
    (10..=20).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit())
}

fn valid_audition_reason(value: &str) -> bool {
    matches!(
        value,
        "finished"
            | "cancelled_preempted"
            | "cancelled_session"
            | "cancelled_revision"
            | "cancelled_muted"
            | "cancelled_device_lost"
    )
}

fn audition_result(
    audio_started: bool,
    audio_ended: bool,
    audio_end_reason: Option<String>,
    visual_status: &'static str,
    visual_reason: Option<String>,
    video_error_code: Option<u8>,
) -> MediaAuditionResult {
    MediaAuditionResult {
        audio_started,
        audio_ended,
        audio_end_reason,
        visual_status,
        visual_reason,
        video_error_code,
    }
}

fn wait_for_audition_result(receiver: &Receiver<AuditionSignal>) -> MediaAuditionResult {
    const START_TIMEOUT: Duration = Duration::from_secs(5);
    const END_TIMEOUT: Duration = Duration::from_secs(30);
    const VISUAL_GRACE: Duration = Duration::from_secs(6);

    let started = Instant::now();
    let (playback_id, has_visual) = loop {
        match receiver.recv_timeout(START_TIMEOUT.saturating_sub(started.elapsed())) {
            Ok(AuditionSignal::Started {
                playback_id,
                has_visual,
            }) => break (playback_id, has_visual),
            Ok(_) => continue,
            Err(_) => {
                return audition_result(
                    false,
                    false,
                    Some("AUDIO_START_UNCONFIRMED".to_owned()),
                    "unknown",
                    Some("AUDITION_RESULT_UNAVAILABLE".to_owned()),
                    None,
                );
            }
        }
    };

    let mut audio_ended = false;
    let mut audio_timed_out = false;
    let mut audio_end_reason = None;
    let mut visual_status = (!has_visual).then_some("none");
    let mut visual_reason = None;
    let mut video_error_code = None;

    let end_deadline = Instant::now() + END_TIMEOUT;
    let mut visual_deadline = None;
    loop {
        if (audio_ended || audio_timed_out) && visual_status.is_some() {
            break;
        }
        let now = Instant::now();
        if !audio_ended && !audio_timed_out && now >= end_deadline {
            audio_end_reason = Some("AUDIO_END_UNCONFIRMED".to_owned());
            audio_timed_out = true;
            visual_deadline.get_or_insert(now + VISUAL_GRACE);
        }
        if has_visual && visual_status.is_none() {
            if visual_deadline.is_none() && audio_ended {
                visual_deadline = Some(now + VISUAL_GRACE);
            }
            if visual_deadline.is_some_and(|deadline| now >= deadline) {
                visual_status = Some("unknown");
                visual_reason = Some("VIDEO_DIAGNOSTIC_UNAVAILABLE".to_owned());
            }
        }
        if audio_end_reason.is_some() && visual_status.is_some() {
            break;
        }

        let mut wait = if audio_ended || audio_timed_out {
            visual_deadline
                .map(|deadline| deadline.saturating_duration_since(now))
                .unwrap_or(VISUAL_GRACE)
        } else {
            end_deadline.saturating_duration_since(now)
        };
        if has_visual && visual_status.is_none() {
            if let Some(deadline) = visual_deadline {
                wait = wait.min(deadline.saturating_duration_since(now));
            }
        }
        match receiver.recv_timeout(wait) {
            Ok(AuditionSignal::Ended {
                playback_id: id,
                reason,
            }) if id == playback_id => {
                audio_ended = true;
                audio_end_reason = Some(reason);
                visual_deadline.get_or_insert(Instant::now() + VISUAL_GRACE);
            }
            Ok(AuditionSignal::Visual(visual)) if visual.playback_id == playback_id => {
                match visual.outcome {
                    crate::overlay::VideoDiagnosticOutcome::Started => {
                        visual_status = Some("shown");
                    }
                    crate::overlay::VideoDiagnosticOutcome::Failed => {
                        visual_status = Some("failed");
                        visual_reason = Some(visual.reason_code.to_owned());
                        video_error_code = visual.error_code;
                    }
                }
            }
            Ok(AuditionSignal::Started { .. })
            | Ok(AuditionSignal::Ended { .. })
            | Ok(AuditionSignal::Visual(_)) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if !audio_ended && !audio_timed_out {
                    audio_end_reason = Some("AUDIO_END_UNCONFIRMED".to_owned());
                    audio_timed_out = true;
                    visual_deadline.get_or_insert(Instant::now() + VISUAL_GRACE);
                    if !has_visual {
                        break;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                audio_end_reason = Some("AUDITION_RESULT_UNAVAILABLE".to_owned());
                if has_visual && visual_status.is_none() {
                    visual_status = Some("unknown");
                    visual_reason = Some("AUDITION_RESULT_UNAVAILABLE".to_owned());
                }
                break;
            }
        }
    }

    audition_result(
        true,
        audio_ended,
        audio_end_reason,
        visual_status.unwrap_or("unknown"),
        visual_reason,
        video_error_code,
    )
}

fn log_audition_result(result: &MediaAuditionResult) {
    crate::log_info!(
        "media",
        "audition_result",
        "pack clip audition lifecycle reported",
        audio_started = result.audio_started,
        audio_ended = result.audio_ended,
        audio_end_reason = result.audio_end_reason.as_deref().unwrap_or("NONE"),
        visual_status = result.visual_status,
        visual_reason = result.visual_reason.as_deref().unwrap_or("NONE"),
        video_error_code_known = result.video_error_code.is_some(),
        video_error_code = result.video_error_code.unwrap_or_default()
    );
}

#[tauri::command(async)]
pub(crate) fn media_audition(
    state: tauri::State<'_, AppState>,
    event_id: String,
    tier: Option<u8>,
    overlay: Option<bool>,
) -> CommandResult<MediaAuditionResult> {
    run_media_audition(
        &state,
        &event_id,
        tier,
        None,
        overlay.unwrap_or(false),
        None,
    )
    .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_audition_variant(
    state: tauri::State<'_, AppState>,
    event_id: String,
    tier: Option<u8>,
    variant_id: String,
    overlay: Option<bool>,
) -> CommandResult<MediaAuditionResult> {
    run_media_audition(
        &state,
        &event_id,
        tier,
        Some(&variant_id),
        overlay.unwrap_or(false),
        None,
    )
    .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_audition_installed_variant(
    state: tauri::State<'_, AppState>,
    install_id: String,
    event_id: String,
    tier: Option<u8>,
    variant_id: String,
) -> CommandResult<MediaAuditionResult> {
    run_media_audition(
        &state,
        &event_id,
        tier,
        Some(&variant_id),
        false,
        Some(&install_id),
    )
    .map_err(CommandError::from)
}

fn run_media_audition(
    state: &AppState,
    event_id: &str,
    tier: Option<u8>,
    variant_id: Option<&str>,
    overlay: bool,
    installed_pack: Option<&str>,
) -> Result<MediaAuditionResult, String> {
    let pending = state.audition.begin()?;
    let session_epoch = crate::intake::lock(&state.runtime.shared)
        .epoch
        .unwrap_or(1);
    let audition = match installed_pack {
        Some(install_id) => state.host.commands.media_audition_installed_variant(
            install_id,
            event_id,
            tier,
            variant_id.unwrap_or_default(),
            session_epoch,
        ),
        None => match variant_id {
            Some(variant_id) => state.host.commands.media_audition_variant(
                event_id,
                tier,
                variant_id,
                session_epoch,
                overlay,
            ),
            None => state
                .host
                .commands
                .media_audition(event_id, tier, session_epoch, overlay),
        },
    };
    if let Err(error) = audition {
        state.audition.finish(pending.ticket);
        return Err(error);
    }
    let result = wait_for_audition_result(&pending.receiver);
    state.audition.finish(pending.ticket);
    log_audition_result(&result);
    Ok(result)
}

#[tauri::command(async)]
pub(crate) fn media_variant_visual_url(
    state: tauri::State<'_, AppState>,
    install_id: String,
    event_id: String,
    tier: Option<u8>,
    variant_id: String,
) -> CommandResult<Value> {
    state
        .host
        .commands
        .media_variant_visual_url(&install_id, &event_id, tier, &variant_id)
        .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_probe_report(
    state: tauri::State<'_, AppState>,
    install_id: String,
    revision: u64,
    path_sha256: String,
    ok: bool,
    duration_ms: u64,
) -> CommandResult<Value> {
    state
        .host
        .commands
        .media_probe_report(&install_id, revision, &path_sha256, ok, duration_ms)
        .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn media_probe_pending(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    state
        .host
        .commands
        .media_probe_pending()
        .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn audio_history(
    state: tauri::State<'_, AppState>,
    limit: Option<u32>,
) -> CommandResult<Vec<Value>> {
    state
        .host
        .commands
        .audio_history(limit)
        .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn match_recap(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    state
        .host
        .commands
        .match_recap()
        .map_err(CommandError::from)
}

#[tauri::command(async)]
pub(crate) fn clear_match_recap(state: tauri::State<'_, AppState>) -> CommandResult<Value> {
    state
        .host
        .commands
        .clear_match_recap()
        .map_err(CommandError::from)
}

/// OVERVIEW-002: own local match history with its computed summary.
#[tauri::command(async)]
pub(crate) fn match_history_get(
    state: tauri::State<'_, AppState>,
    month_start: Option<u64>,
) -> Value {
    state
        .match_history
        .view_with_opendota(&state.opendota.entries(), month_start)
}

/// Overview nemesis: exact-bundle local replay lane facts, projected without player identities.
#[tauri::command(async)]
pub(crate) fn overview_nemesis_get(
    webview: tauri::Webview,
    library: tauri::State<'_, crate::replay_library::ReplayLibrary>,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
    state: tauri::State<'_, AppState>,
) -> CommandResult<Value> {
    require_control(&webview)?;
    crate::overview_insights::local_lane_samples(
        &library,
        analytics.store(),
        &state.match_history.entries(),
    )
    .map_err(CommandError::from)
}

/// Deletes both local and OpenDota match history (user action on the Overview).
#[tauri::command(async)]
pub(crate) fn match_history_clear(
    state: tauri::State<'_, AppState>,
    analytics: tauri::State<'_, crate::analytics::AnalyticsService>,
) -> CommandResult<Value> {
    let local = state.match_history.clear();
    let remote = state.opendota.clear_cache();
    let lanes = analytics.clear_lane_history();
    local?;
    remote?;
    lanes.map_err(str::to_owned)?;
    crate::log_info!(
        "history",
        "match_history_cleared",
        "local, OpenDota and lane histories cleared"
    );
    Ok(json!({"cleared": true}))
}

#[tauri::command]
pub(crate) fn opendota_prefs_get(state: tauri::State<'_, AppState>) -> Value {
    state.opendota.prefs()
}

/// The renderer supplies consent only. A verified GSI account ID is stored when one becomes available.
#[tauri::command]
pub(crate) fn opendota_prefs_set(
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> CommandResult<Value> {
    let account_id = if enabled {
        state.runtime.current_own_account_id()
    } else {
        None
    };
    state
        .opendota
        .set_enabled(enabled, account_id)
        .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) fn opendota_view_get(state: tauri::State<'_, AppState>) -> Value {
    state.opendota.view()
}

/// The Overview polls while waiting for an account; the first verified account is bound and fetched once.
#[tauri::command(async)]
pub(crate) fn opendota_refresh(state: tauri::State<'_, AppState>, retry: bool) -> Value {
    if state.opendota.prefs()["enabled"] == true {
        if let Some(account_id) = state.runtime.current_own_account_id() {
            if state
                .opendota
                .update_account_if_enabled(account_id)
                .is_err()
            {
                return json!({
                    "state": "unavailable", "enabled": true, "cached_entries": 0,
                    "fetched_at": null, "last_attempt_at": null, "retry_available": false
                });
            }
        }
    }
    state.opendota.refresh(retry)
}

/// OVERVIEW-003: the cached or freshly fetched news view (images as data: URLs).
#[tauri::command(async)]
pub(crate) fn news_feed_get(state: tauri::State<'_, AppState>) -> Value {
    state.news.view()
}

/// The user's "retry" on the news column. Fetches only the fixed feed file.
#[tauri::command]
pub(crate) fn news_refresh(state: tauri::State<'_, AppState>) -> Value {
    state.news.refresh()
}

#[tauri::command]
pub(crate) fn news_prefs_get(state: tauri::State<'_, AppState>) -> crate::news::NewsPrefs {
    state.news.prefs()
}

#[tauri::command]
pub(crate) fn news_prefs_set(
    state: tauri::State<'_, AppState>,
    patch: Value,
) -> CommandResult<crate::news::NewsPrefs> {
    state.news.set_prefs(&patch).map_err(CommandError::from)
}

/// Opens a news link in the system browser. The renderer names a shown post and link index;
/// the URL comes only from the validated feed. Refused while a match is running.
#[tauri::command]
pub(crate) fn news_open_link(
    state: tauri::State<'_, AppState>,
    post_id: String,
    index: usize,
) -> Value {
    if (state.match_active)() {
        return json!({"opened": false, "reason": "MATCH_ACTIVE"});
    }
    let Some(url) = state.news.link_url(&post_id, index) else {
        return json!({"opened": false, "reason": "LINK_UNKNOWN"});
    };
    #[cfg(windows)]
    let opened = std::process::Command::new("explorer.exe")
        .arg(&url)
        .spawn()
        .is_ok();
    #[cfg(not(windows))]
    let opened = {
        let _ = url;
        false
    };
    crate::log_info!(
        "news",
        "link_opened",
        "news link open requested",
        opened = opened
    );
    json!({"opened": opened, "reason": if opened { Value::Null } else { json!("OPEN_FAILED") }})
}

#[tauri::command(async)]
pub(crate) fn set_muted(state: tauri::State<'_, AppState>, muted: bool) -> CommandResult<Value> {
    state
        .host
        .commands
        .set_muted(muted)
        .map_err(CommandError::from)
}

fn parse_volume_percent(value: &Value) -> Result<u8, String> {
    value
        .as_i64()
        .filter(|percent| (0..=100).contains(percent))
        .map(|percent| percent as u8)
        .ok_or_else(|| "AUDIO_VOLUME_INVALID".to_owned())
}

#[derive(serde::Serialize)]
pub(crate) struct AudioPrefsReply {
    master_volume_percent: u8,
    hotkeys_enabled: bool,
    hotkeys_registered: bool,
    muted: Option<bool>,
}

fn audio_prefs_reply(prefs: &AudioPrefs, hotkeys_registered: bool) -> AudioPrefsReply {
    AudioPrefsReply {
        master_volume_percent: prefs.master_volume_percent,
        hotkeys_enabled: prefs.hotkeys_enabled,
        hotkeys_registered,
        // The host has no read-only mute snapshot.
        muted: None,
    }
}

fn audio_prefs_snapshot(state: &AppState) -> AudioPrefsReply {
    let hotkeys = lock(&state.hotkeys);
    audio_prefs_reply(&state.audio_prefs.current(), hotkeys.is_registered())
}

fn apply_volume_value(
    prefs: &AudioPrefsService,
    value: &Value,
    source: &'static str,
    emit: impl FnOnce(Value),
) -> Result<(), String> {
    if !matches!(source, "ui" | "hotkey") {
        return Err("AUDIO_VOLUME_INVALID".to_owned());
    }
    let percent = parse_volume_percent(value)?;
    let (_, changed) = prefs.set_volume_percent(percent)?;
    if changed {
        emit(serde_json::json!({"percent": percent, "source": source}));
    }
    Ok(())
}

fn apply_hotkey_step(
    prefs: &AudioPrefsService,
    step: VolumeStep,
    emit: impl FnOnce(Value),
) -> Result<AudioPrefs, String> {
    let (updated, changed) = prefs.step_volume(step)?;
    if changed {
        emit(serde_json::json!({
            "percent": updated.master_volume_percent,
            "source": "hotkey"
        }));
    }
    Ok(updated)
}

fn apply_hotkeys_setting(
    prefs: &AudioPrefsService,
    enabled: bool,
    set_registration: impl FnOnce(bool) -> bool,
) -> Result<(AudioPrefs, bool), String> {
    let (updated, _) = prefs.set_hotkeys_enabled(enabled)?;
    let registered = set_registration(enabled);
    Ok((updated, registered))
}

fn emit_volume_change(app: &tauri::AppHandle, payload: Value) {
    let percent = payload["percent"].as_u64().unwrap_or_default();
    let source = payload["source"].as_str().unwrap_or("ui");
    crate::log_info!(
        "audio",
        "volume_changed",
        "master volume changed",
        percent = percent,
        source = source
    );
    let _ = TauriEmitter::emit(app, "audio://volume", payload);
}

fn log_hotkeys_state(enabled: bool, registered: bool) {
    crate::log_info!(
        "audio",
        "hotkeys_state",
        "global volume hotkeys state",
        enabled = enabled,
        registered = registered
    );
}

fn log_hotkey_start_failure(failure: StartFailure) {
    match failure {
        StartFailure::Registration(error_code) => crate::log_warn!(
            "audio",
            "hotkey_register_failed",
            "global hotkey registration failed",
            error_code = error_code
        ),
        StartFailure::Thread(_error) => crate::log_warn!(
            "audio",
            "hotkey_thread_start_failed",
            "global hotkey thread could not start",
            code = "HOTKEY_THREAD_START_FAILED"
        ),
    }
}

fn volume_callback(app: tauri::AppHandle) -> Arc<dyn Fn(VolumeStep) + Send + Sync + 'static> {
    Arc::new(move |step| {
        let state = app.state::<AppState>();
        if state.host.shutdown_started() {
            return;
        }
        let result = apply_hotkey_step(&state.audio_prefs, step, |payload| {
            emit_volume_change(&app, payload);
        });
        if result.is_err() {
            crate::log_warn!(
                "audio",
                "audio_prefs_write_failed",
                "audio volume preference could not be saved",
                code = "AUDIO_PREFS_WRITE_FAILED"
            );
        }
    })
}

pub(crate) fn start_hotkeys(app: &tauri::AppHandle, state: &AppState) {
    let enabled = state.audio_prefs.current().hotkeys_enabled;
    let callback = volume_callback(app.clone());
    let registered = match lock(&state.hotkeys).set_enabled(enabled, callback) {
        Ok(registered) => registered,
        Err(error) => {
            log_hotkey_start_failure(error);
            false
        }
    };
    log_hotkeys_state(enabled, registered);
}

#[tauri::command(async)]
pub(crate) fn audio_prefs_get(state: tauri::State<'_, AppState>) -> AudioPrefsReply {
    audio_prefs_snapshot(&state)
}

#[tauri::command(async)]
pub(crate) fn audio_set_volume(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    percent: Value,
) -> CommandResult<AudioPrefsReply> {
    apply_volume_value(&state.audio_prefs, &percent, "ui", |payload| {
        emit_volume_change(&app, payload);
    })?;
    Ok(audio_prefs_snapshot(&state))
}

#[tauri::command(async)]
pub(crate) fn audio_set_hotkeys(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> CommandResult<AudioPrefsReply> {
    let mut hotkeys = lock(&state.hotkeys);
    let previously_enabled = state.audio_prefs.current().hotkeys_enabled;
    let callback = volume_callback(app.clone());
    let (prefs, registered) = apply_hotkeys_setting(&state.audio_prefs, enabled, |enabled| {
        match hotkeys.set_enabled(enabled, callback) {
            Ok(registered) => registered,
            Err(error) => {
                log_hotkey_start_failure(error);
                false
            }
        }
    })?;
    drop(hotkeys);
    if previously_enabled != enabled {
        log_hotkeys_state(enabled, registered);
    }
    Ok(audio_prefs_reply(&prefs, registered))
}

#[tauri::command(async)]
pub(crate) fn demo_available() -> bool {
    #[cfg(any(feature = "demo", debug_assertions))]
    {
        let enabled = std::env::var("KOHBOR_DEMO").ok();
        crate::demo::demo_enabled(enabled.as_deref())
    }
    #[cfg(not(any(feature = "demo", debug_assertions)))]
    {
        false
    }
}

#[cfg(any(feature = "demo", debug_assertions))]
#[tauri::command(async)]
pub(crate) fn demo_trigger(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    event_id: String,
    tier: Option<u8>,
) -> CommandResult<()> {
    if state.host.shutdown_started() {
        return Err("CANCELLED".into());
    }
    let enabled = std::env::var("KOHBOR_DEMO").ok();
    if !crate::demo::demo_enabled(enabled.as_deref()) {
        return Err("CAPABILITY_UNAVAILABLE".into());
    }
    let event = crate::demo::demo_event(&event_id, tier).map_err(str::to_owned)?;

    let _ = tauri::Emitter::emit(
        &app,
        "overlay://demo",
        serde_json::json!({"source": "demo"}),
    );
    state.host.demo_offer(event).map_err(CommandError::from)
}

/// Called on Tauri's protocol thread. It only snapshots request fields and
/// enqueues the response continuation into the bounded `media-serve` lane.
pub(crate) fn media_protocol_handler(
    context: tauri::UriSchemeContext<'_, tauri::Wry>,
    request: tauri::http::Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    let protocol_request = crate::media::protocol::ProtocolRequest {
        method: request.method().as_str().to_owned(),
        path: request.uri().path().to_owned(),
        query: request.uri().query().map(str::to_owned),
        range: request
            .headers()
            .get(tauri::http::header::RANGE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned),
    };
    // The webview can ask for media before `setup()` has managed `AppState`.
    // `state()` panics in that window and aborts the app; answer 503 instead.
    let Some(state) = context.app_handle().try_state::<AppState>() else {
        crate::log_info!(
            "media",
            "protocol_early_request",
            "media protocol request arrived before app state was ready"
        );
        responder.respond(media_http_response(
            crate::host::unavailable_protocol_response(),
        ));
        return;
    };
    state
        .host
        .dispatch_protocol(protocol_request, move |response| {
            if !(200..300).contains(&response.status) {
                crate::log_info!(
                    "media",
                    "protocol_response",
                    "media protocol request returned a non-success response",
                    status = response.status,
                    reason_code = response.reason_code.unwrap_or("MEDIA_RESPONSE_UNKNOWN")
                );
            }
            responder.respond(media_http_response(response));
        });
}

fn media_http_response(
    response: crate::media::protocol::ProtocolResponse,
) -> tauri::http::Response<Vec<u8>> {
    let mut output = tauri::http::Response::new(response.body);
    *output.status_mut() = tauri::http::StatusCode::from_u16(response.status)
        .unwrap_or(tauri::http::StatusCode::SERVICE_UNAVAILABLE);
    for (name, value) in response.headers {
        if let (Ok(name), Ok(value)) = (
            tauri::http::header::HeaderName::from_bytes(name.as_bytes()),
            tauri::http::header::HeaderValue::from_str(&value),
        ) {
            output.headers_mut().insert(name, value);
        }
    }
    output
}

#[cfg(test)]
mod media_protocol_tests {
    use super::media_http_response;

    #[test]
    fn early_request_response_is_503_not_a_panic() {
        let output = media_http_response(crate::host::unavailable_protocol_response());
        assert_eq!(
            output.status(),
            tauri::http::StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            output
                .headers()
                .get("Cache-Control")
                .and_then(|v| v.to_str().ok()),
            Some("no-store")
        );
    }

    #[test]
    fn unknown_status_falls_back_to_503() {
        let mut response = crate::host::unavailable_protocol_response();
        response.status = 1000;
        let output = media_http_response(response);
        assert_eq!(
            output.status(),
            tauri::http::StatusCode::SERVICE_UNAVAILABLE
        );
    }
}

#[cfg(test)]
mod audio_volume_tests {
    use super::{
        apply_hotkey_step, apply_hotkeys_setting, apply_volume_value, audio_prefs_reply,
        parse_volume_percent,
    };
    use crate::audio_prefs::{AudioPrefs, AudioPrefsService, AudioPrefsStore};
    use crate::hotkeys::VolumeStep;
    use serde_json::{json, Value};
    use std::sync::{Arc, Mutex};

    struct FakeStore(Mutex<AudioPrefs>);

    impl AudioPrefsStore for FakeStore {
        fn load(&self) -> AudioPrefs {
            *self.0.lock().unwrap()
        }

        fn save(&self, prefs: &AudioPrefs) -> Result<(), String> {
            *self.0.lock().unwrap() = *prefs;
            Ok(())
        }
    }

    fn service(initial: AudioPrefs) -> (AudioPrefsService, Arc<FakeStore>) {
        let store = Arc::new(FakeStore(Mutex::new(initial)));
        let service = AudioPrefsService::with_store(store.clone());
        (service, store)
    }

    #[test]
    fn volume_parser_accepts_both_bounds() {
        assert_eq!(parse_volume_percent(&json!(0)), Ok(0));
        assert_eq!(parse_volume_percent(&json!(100)), Ok(100));
    }

    #[test]
    fn volume_parser_accepts_an_integer() {
        assert_eq!(parse_volume_percent(&json!(55)), Ok(55));
    }

    #[test]
    fn volume_parser_rejects_non_integer_json_numbers() {
        assert!(parse_volume_percent(&json!(55.0)).is_err());
    }

    #[test]
    fn volume_parser_rejects_strings_and_booleans() {
        assert!(parse_volume_percent(&json!("55")).is_err());
        assert!(parse_volume_percent(&json!(true)).is_err());
    }

    #[test]
    fn volume_parser_rejects_values_outside_zero_to_one_hundred() {
        assert!(parse_volume_percent(&json!(-1)).is_err());
        assert!(parse_volume_percent(&json!(101)).is_err());
    }

    #[test]
    fn ui_volume_handler_persists_and_emits_the_named_event_payload() {
        let (service, store) = service(AudioPrefs::default());
        let events = Arc::new(Mutex::new(Vec::<Value>::new()));
        let emitted = events.clone();

        apply_volume_value(&service, &json!(65), "ui", move |payload| {
            emitted.lock().unwrap().push(payload);
        })
        .unwrap();

        assert_eq!(store.load().master_volume_percent, 65);
        assert_eq!(
            events.lock().unwrap().as_slice(),
            &[json!({"percent": 65, "source": "ui"})]
        );
    }

    #[test]
    fn hotkey_volume_handler_steps_from_the_current_persisted_value() {
        let initial = AudioPrefs {
            master_volume_percent: 55,
            hotkeys_enabled: true,
        };
        let (service, store) = service(initial);
        let events = Arc::new(Mutex::new(Vec::<Value>::new()));
        let emitted = events.clone();

        apply_hotkey_step(&service, VolumeStep::Increase, move |payload| {
            emitted.lock().unwrap().push(payload);
        })
        .unwrap();

        assert_eq!(store.load().master_volume_percent, 65);
        assert_eq!(
            events.lock().unwrap().as_slice(),
            &[json!({"percent": 65, "source": "hotkey"})]
        );
    }

    #[test]
    fn hotkey_setting_handler_persists_and_calls_the_registration_boundary() {
        let (service, store) = service(AudioPrefs::default());
        let mut requested = None;

        let (prefs, registered) = apply_hotkeys_setting(&service, false, |enabled| {
            requested = Some(enabled);
            false
        })
        .unwrap();

        assert_eq!(requested, Some(false));
        assert!(!store.load().hotkeys_enabled);
        assert_eq!(prefs, store.load());
        assert!(!registered);
    }

    #[test]
    fn shared_prefs_reply_serializes_registration_and_unknown_mute_state() {
        for (enabled, registered) in [(true, true), (true, false), (false, false)] {
            let reply = audio_prefs_reply(
                &AudioPrefs {
                    master_volume_percent: 37,
                    hotkeys_enabled: enabled,
                },
                registered,
            );
            assert_eq!(
                json!(reply),
                json!({
                    "master_volume_percent": 37,
                    "hotkeys_enabled": enabled,
                    "hotkeys_registered": registered,
                    "muted": null
                })
            );
        }
    }
}

#[cfg(test)]
mod audition_result_tests {
    use super::{wait_for_audition_result, AuditionSignal};
    use crate::overlay::{VideoDiagnostic, VideoDiagnosticOutcome};
    use std::sync::mpsc;

    fn result_with_visual(outcome: Option<VideoDiagnosticOutcome>) -> super::MediaAuditionResult {
        let (sender, receiver) = mpsc::channel();
        sender
            .send(AuditionSignal::Started {
                playback_id: "pb_0000000001".to_owned(),
                has_visual: outcome.is_some(),
            })
            .expect("send started lifecycle");
        if let Some(outcome) = outcome {
            sender
                .send(AuditionSignal::Visual(VideoDiagnostic {
                    playback_id: "pb_0000000001".to_owned(),
                    event_type: Some("audition".to_owned()),
                    outcome,
                    error_code: (outcome == VideoDiagnosticOutcome::Failed).then_some(4),
                    reason_code: if outcome == VideoDiagnosticOutcome::Failed {
                        "VIDEO_ERROR"
                    } else {
                        "NONE"
                    },
                }))
                .expect("send video lifecycle");
        }
        sender
            .send(AuditionSignal::Ended {
                playback_id: "pb_0000000001".to_owned(),
                reason: "finished".to_owned(),
            })
            .expect("send ended lifecycle");
        wait_for_audition_result(&receiver)
    }

    #[test]
    fn audition_result_distinguishes_visual_started_failed_and_none() {
        let shown = result_with_visual(Some(VideoDiagnosticOutcome::Started));
        assert!(shown.audio_started && shown.audio_ended);
        assert_eq!(shown.audio_end_reason.as_deref(), Some("finished"));
        assert_eq!(shown.visual_status, "shown");
        assert_eq!(shown.visual_reason, None);

        let failed = result_with_visual(Some(VideoDiagnosticOutcome::Failed));
        assert_eq!(failed.visual_status, "failed");
        assert_eq!(failed.visual_reason.as_deref(), Some("VIDEO_ERROR"));
        assert_eq!(failed.video_error_code, Some(4));

        let none = result_with_visual(None);
        assert_eq!(none.visual_status, "none");
        assert_eq!(none.visual_reason, None);
        assert_eq!(none.video_error_code, None);
    }
}

#[cfg(test)]
mod library_change_tests {
    use serde_json::json;

    /// A Packs page opened during a slow change gives up reading the list; it reads again when
    /// the host says that the change has ended, also when it failed.
    #[test]
    fn every_slow_pack_change_tells_the_packs_page_when_it_ends() {
        let source = include_str!("commands.rs");
        for command in [
            "media_install_bytes",
            "media_install",
            "media_activate",
            "media_uninstall",
            "media_loadout_set",
        ] {
            let at = source
                .find(&format!("pub(crate) fn {command}(\n"))
                .unwrap_or_else(|| panic!("{command} exists"));
            let body = &source[at..at + source[at..].find("\n}\n").unwrap()];
            assert!(body.contains("announce_library_change(&app"), "{command}");
        }
        let page = include_str!("../../src/packs/PacksPage.tsx");
        assert!(page.contains(&format!("listen(\"{}\"", super::LIBRARY_CHANGED_EVENT)));
    }

    #[test]
    fn an_installed_pack_is_announced_by_the_activation_that_follows() {
        let installed = Ok(json!({"status": "installed"}));
        assert!(!super::install_is_the_last_step(&installed));
        assert!(super::install_is_the_last_step(&Ok(
            json!({"status": "rejected"})
        )));
        assert!(super::install_is_the_last_step(&Err(
            "MEDIA_INVALID".to_owned()
        )));
    }
}

#[cfg(test)]
mod replay_auto_fetch_command_tests {
    use super::persist_replay_auto_fetch_change;
    use std::cell::Cell;

    #[test]
    fn disabling_revokes_before_a_failed_settings_persist() {
        let revoked = Cell::new(false);
        let result = persist_replay_auto_fetch_change(
            false,
            || revoked.set(true),
            || {
                assert!(revoked.get());
                Err("settings_write_failed".to_owned())
            },
        );
        assert_eq!(result, Err("settings_write_failed".to_owned()));
        assert!(revoked.get());
    }
}

#[cfg(test)]
mod topbar_reader_setting_command_tests {
    use super::{topbar_reader_setting_get_with, topbar_reader_setting_set_with};
    use crate::intake;
    use std::cell::Cell;

    #[test]
    fn setting_get_and_set_round_trip_through_host_persistence() {
        let dir = std::env::temp_dir().join(format!(
            "kohbor-topbar-command-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let applied = Cell::new(None);

        assert!(topbar_reader_setting_get_with(&dir));
        assert_eq!(
            topbar_reader_setting_set_with(&dir, false, |enabled| applied.set(Some(enabled))),
            Ok(false)
        );
        assert_eq!(applied.get(), Some(false));
        assert!(!topbar_reader_setting_get_with(&dir));
        assert_eq!(
            topbar_reader_setting_set_with(&dir, true, |enabled| applied.set(Some(enabled))),
            Ok(true)
        );
        assert_eq!(applied.get(), Some(true));
        assert!(topbar_reader_setting_get_with(&dir));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_persist_does_not_apply_the_capture_setting() {
        let dir = std::env::temp_dir().join(format!(
            "kohbor-topbar-command-fail-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(intake::settings_path(&dir)).unwrap();
        let applied = Cell::new(false);
        assert!(topbar_reader_setting_set_with(&dir, false, |_| applied.set(true)).is_err());
        assert!(!applied.get());
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod voice_command_tests {
    use super::{voice_set_mic_consent_with, voice_status_with};
    use crate::settings;
    use crate::voice::host::testing::rig;
    use crate::voice::host::{Providers, StatusState};
    use std::sync::atomic::Ordering;

    fn dir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kohbor-voice-cmd-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn enabling_needs_the_accepted_disclosure_and_revoking_does_not() {
        let dir = dir();
        let r = rig(false);
        assert_eq!(
            voice_set_mic_consent_with(&dir, &r.host, true, false),
            Err("CONSENT_REQUIRED".to_owned())
        );
        assert!(!settings::voice_mic_consent(&dir));
        assert_eq!(
            voice_set_mic_consent_with(&dir, &r.host, true, true),
            Ok(true)
        );
        assert!(settings::voice_mic_consent(&dir));
        assert_eq!(
            voice_set_mic_consent_with(&dir, &r.host, false, false),
            Ok(false)
        );
        assert!(!settings::voice_mic_consent(&dir));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn status_reads_the_persisted_consent_and_is_honest_about_the_stubs() {
        let dir = dir();
        let r = rig(false);
        let off = voice_status_with(&dir, &r.host, false);
        assert!(!off.mic_consent);
        assert_eq!(off.providers, Providers::Unavailable);
        assert_eq!(off.state, StatusState::Unavailable);
        voice_set_mic_consent_with(&dir, &r.host, true, true).unwrap();
        let on = voice_status_with(&dir, &r.host, true);
        assert!(on.mic_consent && on.ptt_registered);
        // Consent alone never makes a stub provider look ready.
        assert_eq!(on.providers, Providers::Unavailable);
        assert_eq!(on.state, StatusState::Unavailable);
        assert_eq!(r.opens.load(Ordering::SeqCst), 0, "status opens no device");
        let text = serde_json::to_string(&on).unwrap();
        assert!(!text.contains("ready"), "{text}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_status_reply_carries_only_closed_names() {
        let dir = dir();
        let r = rig(true);
        r.host
            .on_ptt_edge(crate::ptt_hotkey::PttEdge::Press { at: 0 })
            .unwrap();
        r.wait(|s| s.last_outcome.is_some());
        let json = serde_json::to_value(voice_status_with(&dir, &r.host, false)).unwrap();
        assert_eq!(json["last_outcome"], "failed");
        assert_eq!(json["failure_kind"], "device_missing");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn voice_live_is_control_window_only_and_closed() {
        // The command checks the window label before it reads anything.
        let source = include_str!("commands.rs");
        let at = source.find("pub(crate) fn voice_live(").unwrap();
        let body = &source[at..at + 400];
        assert!(body.contains("require_control(&webview)?;"), "{body}");
        let r = rig(true);
        let json = serde_json::to_value(super::voice_live_with(&r.host)).unwrap();
        let mut keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "budget",
                "elapsed_ms_in_state",
                "events",
                "failure_kind",
                "failure_stage",
                "game_data",
                "live_mic_level",
                "state",
                "turn",
            ]
        );
        assert_eq!(json["live_mic_level"], 0);
        assert_eq!(json["events"], serde_json::json!([]));
    }

    #[test]
    fn a_refused_press_shows_in_the_live_ring_without_opening_the_microphone() {
        let r = rig(false);
        r.host
            .on_ptt_edge(crate::ptt_hotkey::PttEdge::Press { at: 0 })
            .unwrap();
        r.wait(|s| s.last_outcome.is_some());
        let json = serde_json::to_value(super::voice_live_with(&r.host)).unwrap();
        assert_eq!(json["events"][0]["event"], "consent_off");
        assert_eq!(json["events"][0]["turn"], 0);
        assert_eq!(r.opens.load(std::sync::atomic::Ordering::SeqCst), 0);
    }
}

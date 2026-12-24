//! Kohbor desktop host (M1 slice): containment, game-state intake, runtime status.

mod account_devices;
mod account_gate;
// Demo/Lab-only account scaffolding: parts of the recovery/delete flow are not wired to a command yet.
#[cfg(feature = "demo")]
#[allow(dead_code)]
mod account_host;
mod account_supabase;
mod account_support;
mod analytics;
pub mod atomic;
mod audio;
mod audio_prefs;
mod booster;
mod capture_host;
mod clock;
mod command_error;
mod commands;
pub mod containment;
mod diag;
mod draft_bar;
mod draft_roster;
mod enemy_timers;
mod game_data;
mod gamedata_bundle;
mod gamedata_delivery;
mod gamedata_store;
mod gsi_facts;
mod hero_stats;
pub mod host;
mod hotkeys;
mod hud;
pub mod instance;
pub mod intake;
pub mod latency;
mod layout;
pub mod logging;
mod match_history;
mod measure;
mod media;
mod mixer;
mod news;
mod objectives;
mod opendota;
mod orb;
mod output_gate;
mod overview_insights;
mod portraits;
mod post_game_replay;
mod ptt_hotkey;
mod replay_autofetch;
mod replay_library;
mod risk_admission;
mod risk_test_cue;
mod scoreboard_reader;
pub mod secrets;
pub mod settings;
mod show_hotkey;
pub mod status;
mod steam;
mod support;
// In-game top-bar reader core (DEC-TOPBAR-CV): pure logic, not wired into the capture host yet.
#[allow(dead_code)]
mod topbar_cv;
mod tray;
mod update;
mod util;
mod version;
mod voice;
#[cfg(any(feature = "lab", debug_assertions))]
mod window_style_probe;

macro_rules! log_native_window_style {
    ($window:expr, $step:expr) => {{
        #[cfg(any(feature = "lab", debug_assertions))]
        {
            window_style_probe::log_window($window, $step);
        }
    }};
}

macro_rules! generate_handler_with_updater_commands {
    ($($(#[$meta:meta])* $command:path),* $(,)?) => {{
        #[cfg(feature = "updater")]
        {
            tauri::generate_handler![
                $($(#[$meta])* $command,)*
                // COMMAND_REGISTRATION_UPDATER_BEGIN
                commands::update_check,
                commands::update_download,
                commands::update_install
                // COMMAND_REGISTRATION_UPDATER_END
            ]
        }
        #[cfg(not(feature = "updater"))]
        {
            tauri::generate_handler![$($(#[$meta])* $command),*]
        }
    }};
}

macro_rules! with_common_commands {
    ($callback:ident; $($extra:tt)*) => {
        $callback![
            // COMMAND_REGISTRATION_COMMON_BEGIN
            commands::app_version,
            commands::draft_stats_prefs_get,
            commands::draft_stats_prefs_set,
            commands::draft_stats_retry,
            commands::draft_column_view,
            commands::update_status,
            commands::update_open_release_page,
            portraits::hero_portrait,
            portraits::creep_portrait,
            portraits::timer_icon,
            game_data::game_data_snapshot,
            booster::booster_status,
            booster::booster_set,
            booster::booster_test,
            risk_test_cue::risk_test_cue_status,
            risk_test_cue::risk_test_cue_set,
            measure::measure_health_status,
            measure::measure_health_grant,
            measure::measure_health_revoke,
            measure::usage::measure_usage_status,
            measure::usage::measure_usage_grant,
            measure::usage::measure_usage_revoke,
            measure::usage::measure_usage_page,
            gamedata_bundle::gamedata_text,
            gamedata_bundle::gamedata_image,
            gamedata_delivery::gamedata_delivery_get,
            gamedata_delivery::gamedata_delivery_refresh,
            gamedata_delivery::gamedata_delivery_prefs_set,
            support::support_report_build,
            support::support_ticket_review,
            support::support_ticket_send,
            support::support_queue_list,
            support::support_queue_send,
            support::support_queue_cancel,
            support::support_tickets_list,
            support::support_ticket_get,
            support::support_ticket_reply,
            support::support_ticket_delete,
            steam::launch_dota,
            steam::steam_status,
            commands::log_tail,
            commands::log_dir,
            commands::log_open_folder,
            commands::log_frontend,
            commands::log_set_level,
            commands::runtime_get_status,
            commands::own_snapshot,
            commands::objective_read_model,
            enemy_timers::enemy_timers_list,
            enemy_timers::enemy_timers_start,
            enemy_timers::enemy_timers_reset,
            enemy_timers::enemy_timers_set_level,
            commands::last_seen_read_model,
            commands::gsi_setup,
            commands::gsi_setup_facts,
            commands::settings_get,
            commands::settings_patch,
            commands::topbar_reader_setting_get,
            commands::topbar_reader_setting_set,
            commands::replay_auto_fetch_set,
            commands::objective_prefs_get,
            commands::objective_prefs_patch,
            commands::layout_get,
            commands::layout_patch,
            commands::layout_reset,
            commands::media_inspect,
            commands::media_package_summary,
            commands::media_package_size_limit,
            commands::media_package_summary_bytes,
            commands::media_install,
            commands::media_install_bytes,
            commands::media_activate,
            commands::media_uninstall,
            commands::media_cancel_pending_activation,
            commands::media_loadout_get,
            commands::media_loadout_set,
            commands::media_loadout_cancel,
            commands::media_list,
            commands::media_pack_summaries,
            commands::media_cabinet,
            commands::media_event_map,
            commands::media_installed_event_map,
            commands::media_audition,
            commands::media_audition_variant,
            commands::media_audition_installed_variant,
            commands::media_variant_visual_url,
            commands::media_probe_report,
            commands::media_probe_pending,
            commands::audio_history,
            commands::match_recap,
            commands::clear_match_recap,
            commands::match_history_get,
            commands::match_history_clear,
            commands::overview_nemesis_get,
            post_game_replay::post_game_replay_summary,
            post_game_replay::post_game_replay_state,
            commands::hero_benchmarks_state_get,
            commands::hero_benchmarks_set,
            commands::hero_benchmarks_bracket_set,
            commands::hero_benchmarks_get,
            commands::opendota_prefs_get,
            commands::opendota_prefs_set,
            commands::opendota_view_get,
            commands::opendota_refresh,
            commands::news_feed_get,
            commands::news_refresh,
            commands::news_prefs_get,
            commands::news_prefs_set,
            commands::replay_library_list,
            commands::replay_library_pick_file,
            commands::replay_library_open,
            commands::replay_library_parse,
            commands::replay_library_reparse,
            commands::replay_library_remove,
            commands::replay_library_clear,
            commands::replay_library_pin,
            commands::replay_library_open_folder,
            commands::replay_library_watcher_state,
            commands::replay_library_retention_preview,
            commands::replay_library_retention_save,
            commands::analytics_provider_list,
            commands::analytics_provider_endpoint_set,
            commands::analytics_custom_endpoint_register,
            commands::analytics_provider_verified_set,
            commands::analytics_provider_models_fetch,
            commands::analytics_key_status,
            commands::analytics_key_set,
            commands::analytics_key_delete,
            commands::analytics_provider_key_status,
            commands::analytics_provider_key_set,
            commands::analytics_provider_key_delete,
            commands::analytics_settings_get,
            commands::analytics_settings_patch,
            commands::analytics_consent_set,
            commands::analytics_ledger_list,
            commands::analytics_notes_list,
            commands::analytics_note_read,
            commands::analytics_note_delete,
            commands::analytics_note_open_folder,
            commands::analytics_note_save_text,
            commands::analytics_own_hero_set,
            commands::analytics_chat_submit,
            commands::analytics_chat_transcript,
            commands::analytics_chat_start_from_summary,
            commands::analytics_knowledge_get,
            commands::analytics_match_data_delete,
            commands::analytics_orphans_list,
            commands::analytics_lane_calibration_get,
            commands::analytics_lane_calibration_run,
            commands::analytics_lane_review_start,
            commands::analytics_lane_review_current,
            commands::analytics_lane_review_submit_blind,
            commands::analytics_lane_review_submit_half_blind,
            commands::analytics_lane_review_next,
            commands::analytics_lane_review_export,
            commands::analytics_saved_analysis_read,
            commands::analytics_report_generate,
            commands::analytics_chat_cancel,
            commands::news_open_link,
            commands::set_muted,
            commands::audio_prefs_get,
            commands::audio_set_volume,
            commands::audio_set_hotkeys,
            show_hotkey::shell_hotkey_get,
            show_hotkey::shell_hotkey_set,
            ptt_hotkey::ptt_hotkey_get,
            ptt_hotkey::ptt_hotkey_set,
            commands::voice_status,
            commands::voice_last_turn,
            commands::voice_live,
            commands::voice_set_mic_consent,
            commands::advice_request,
            commands::advice_cancel,
            account_devices::devices_list,
            account_devices::devices_share_set,
            account_supabase::account_status,
            account_supabase::account_sign_in,
            account_supabase::account_cancel_sign_in,
            account_supabase::account_sign_out,
            account_supabase::account_window,
            account_supabase::account_window_close,
            account_supabase::account_window_drag,
            capture_host::minimap_subscribe,
            capture_host::draft_bar_read,
            capture_host::capture_status,
            capture_host::capture_invalidate,
            capture_host::capture_retry,
            capture_host::capture_get_config,
            capture_host::capture_set_config,
            capture_host::capture_reset_crop,
            capture_host::capture_propose_crop,
            capture_host::capture_accept_proposal,
            capture_host::capture_confirm_crop,
            orb::host::orb_prefs_get,
            orb::host::orb_prefs_set,
            orb::host::orb_click,
            orb::host::orb_panel_height,
            orb::host::mixer_get,
            orb::host::mixer_set,
            orb::host::mixer_focus_toggle,
            commands::demo_available,
            // COMMAND_REGISTRATION_COMMON_END
            $($extra)*
        ]
    };
}

/// Runs the application only after containment succeeds.
///
/// On failure, reports a sanitized error containing the failed containment step
/// and returns exit code 1 without launching the UI or sidecar path.
pub fn start_with(
    establish: impl FnOnce() -> Result<(), &'static str>,
    launch: impl FnOnce(),
    report: impl FnOnce(&str),
) -> i32 {
    match establish() {
        Ok(()) => {
            launch();
            0
        }
        Err(step) => {
            report(&format!("CPU_CONTAINMENT_FAILED ({step})"));
            1
        }
    }
}

use containment::{Sample, Sampler, Throttle};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Emitter as TauriEmitter, Listener, Manager};

pub(crate) struct AppState {
    pub(crate) runtime: Arc<intake::Runtime>,
    pub(crate) host: host::Host,
    #[cfg(feature = "updater")]
    pub(crate) updater: update::UpdateController<update::plugin::PluginBackend>,
    #[cfg(not(feature = "updater"))]
    pub(crate) updater: update::UpdateController<update::NullBackend>,
    pub(crate) match_active: Arc<dyn Fn() -> bool + Send + Sync>,
    pub(crate) settings_dir: PathBuf,
    pub(crate) audio_prefs: audio_prefs::AudioPrefsService,
    pub(crate) hotkeys: Mutex<hotkeys::Controller>,
    /// UI-013 show-app hotkey (on by default, remappable).
    pub(crate) show_hotkey: show_hotkey::Service,
    /// VOICE-002 push-to-talk hotkey (default off: nothing is registered until the user enables it).
    pub(crate) ptt_hotkey: ptt_hotkey::Service,
    /// VOICE-001/006/007 voice worker with the unavailable default providers (no device).
    pub(crate) voice: Arc<voice::host::VoiceHost>,
    /// ADVICE-001 manual advice (text only, behind the answer gate; its handle preempts on a critical cue).
    pub(crate) advice: Arc<voice::manual_advice::AdviceHost>,
    pub(crate) hud: Mutex<hud::Controller>,
    pub(crate) layout: layout::LayoutService,
    pub(crate) audition: commands::AuditionTracker,
    /// Serializes all commands that may replace user-settings.json.
    pub(crate) settings_gate: Mutex<()>,
    pub(crate) sample: Arc<Mutex<(Sample, bool)>>,
    pub(crate) revision: AtomicU64,
    /// MEDIA-009 session volume on its own COM thread.
    pub(crate) mixer: mixer::service::MixerService,
    /// UI-009 / UI-011 edge orb (off unless enabled in Settings).
    pub(crate) orb: orb::host::OrbHost,
    /// Default-off public statistics and the native draft column.
    pub(crate) hero_stats: hero_stats::host::HeroStatsHost,
    /// Separate optional OpenDota hero benchmarks for Analytics comparisons.
    pub(crate) benchmarks: hero_stats::benchmarks::BenchmarksHost,
    pub(crate) objectives: objectives::ObjectiveHost,
    pub(crate) enemy_timers: enemy_timers::EnemyTimersHost,
    /// OVERVIEW-002 local own-match history (written by intake, read by the Overview).
    pub(crate) match_history: match_history::MatchHistoryStore,
    /// Opt-in, own-account OpenDota cache; never populated while consent is off.
    pub(crate) opendota: Arc<opendota::OpenDotaService>,
    /// Independent opt-in replay lookup/download state machine (MEM-008).
    pub(crate) replay_auto_fetch: replay_autofetch::ReplayAutoFetch,
    /// OVERVIEW-003 community news (one fixed GitHub file, on by default, off switch).
    pub(crate) news: news::NewsService,
}

impl host::Emitter for tauri::AppHandle<tauri::Wry> {
    fn emit(&self, event: &str, payload: Value) {
        let _ = TauriEmitter::emit(self, event, payload);
    }
}

/// The application data directory. Demo builds may redirect it with `KOHBOR_DATA_DIR` (only together
/// with `KOHBOR_DEMO=1`) so the demo never touches the real packs; release builds ignore the variable.
fn data_dir(app: &tauri::App<tauri::Wry>) -> tauri::Result<std::path::PathBuf> {
    #[cfg(any(feature = "demo", feature = "lab", debug_assertions))]
    {
        if let Some(dir) = demo_data_dir_override() {
            std::fs::create_dir_all(&dir)?;
            demo::seed_test_token(&dir);
            return Ok(dir);
        }
    }
    app.path().app_data_dir()
}

#[cfg(any(feature = "demo", debug_assertions))]
fn demo_data_dir_override() -> Option<std::path::PathBuf> {
    let demo = std::env::var("KOHBOR_DEMO").ok();
    let requested = std::env::var("KOHBOR_DATA_DIR").ok();
    demo::data_dir_override(demo.as_deref(), requested.as_deref())
}

#[cfg(not(any(feature = "demo", debug_assertions)))]
fn demo_data_dir_override() -> Option<std::path::PathBuf> {
    None
}

/// Initialise logging before the instance guard or Tauri setup can fail. On Windows,
/// `app.path().app_data_dir()` resolves the roaming data root plus the configured bundle
/// identifier; the demo override follows the same rule as `data_dir()` below.
pub fn initialize_logging() {
    logging::initialize(log_data_dir().as_deref());
}

/// Hang and crash evidence (docs/design/HANG-CRASH-EVIDENCE.md). Only the instance that owns the
/// single-instance guard may call this: it rewrites the run-state file.
pub fn start_evidence() {
    if let Some(data_dir) = log_data_dir() {
        let version = version::AppVersion::current().version.to_string();
        diag::start(&data_dir, &version);
        diag::stage(diag::Stage::Instance);
    }
}

/// The run ended on purpose.
pub fn finish_evidence() {
    diag::clean_exit();
}

fn log_data_dir() -> Option<std::path::PathBuf> {
    demo_data_dir_override().or_else(|| {
        let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let identifier = context.config().identifier.clone();
        #[cfg(windows)]
        let root = std::env::var_os("APPDATA").map(std::path::PathBuf::from);
        #[cfg(not(windows))]
        let root = std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(std::path::PathBuf::from)
                    .map(|home| home.join(".local").join("share"))
            });
        root.map(|path| path.join(identifier))
    })
}

/// Place the overlay on the primary monitor. Returns false (and the caller keeps the window hidden)
/// when the monitor or the geometry cannot be applied. Called again before every show so a changed
/// display layout is followed.
fn place_overlay_window(window: &tauri::WebviewWindow<tauri::Wry>) -> bool {
    let monitor = match window.primary_monitor() {
        Ok(Some(monitor)) => monitor,
        Ok(None) => {
            crate::log_warn!("overlay", "placement_unavailable", "no primary monitor");
            return false;
        }
        Err(error) => {
            crate::log_warn!("overlay", "placement_unavailable", format!("{error}"));
            return false;
        }
    };
    let position = monitor.position();
    let size = monitor.size();
    // Fail closed when the (dev) layout disables the banner: the window stays hidden.
    let Some(rect) = overlay::place_overlay_with(
        &overlay::MonitorRect {
            x: position.x,
            y: position.y,
            w: size.width,
            h: size.height,
        },
        &overlay::effective_banner_layout(),
    ) else {
        return false;
    };
    let moved = window.set_position(tauri::PhysicalPosition::new(rect.x, rect.y));
    let sized = window.set_size(tauri::PhysicalSize::new(rect.w, rect.h));
    if let Err(error) = moved.as_ref().and(sized.as_ref()) {
        crate::log_warn!("overlay", "placement_failed", format!("{error}"));
        return false;
    }
    true
}

/// WebView2 arguments shared by every window (WebView2 requires equal arguments for windows that
/// share one data directory). They keep Chromium from throttling or pausing the Live minimap when the
/// window is behind the borderless game. Must equal `additionalBrowserArgs` in tauri.conf.json.
const WEBVIEW2_BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows";

struct OverlayWindowBundle {
    window: tauri::WebviewWindow<tauri::Wry>,
    visibility: overlay::OverlayVisibilityMachine,
}

/// Tauri's `hwnd()` comes from its own `windows` crate version; rebuild it as this crate's `HWND`.
#[cfg(windows)]
fn overlay_hwnd(
    window: &tauri::WebviewWindow<tauri::Wry>,
) -> Option<windows::Win32::Foundation::HWND> {
    window
        .hwnd()
        .ok()
        .map(|hwnd| windows::Win32::Foundation::HWND(hwnd.0))
}

#[cfg(windows)]
fn overlay_has_no_activate_style(window: &tauri::WebviewWindow<tauri::Wry>) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE,
    };

    let Some(hwnd) = overlay_hwnd(window) else {
        return false;
    };
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    ex_style & WS_EX_NOACTIVATE.0 != 0
}

#[cfg(windows)]
fn overlay_is_foreground(window: &tauri::WebviewWindow<tauri::Wry>) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    overlay_hwnd(window).is_some_and(|hwnd| unsafe { GetForegroundWindow() } == hwnd)
}

/// Map a transparent in-game window without making it the active window.
///
/// The pinned Tauri Wry/Tao `show()` path updates Tao's visibility state and uses `SW_SHOWNOACTIVATE` when
/// `focused(false)` is set. This host keeps the paired raw show/hide path and its current map timing; before showing,
/// it explicitly refreshes Tao's undecorated frame while preserving the no-activate call. A failed refresh is logged
/// but never short-circuits the no-activate show attempt, so it cannot by itself leave the overlay hidden.
#[cfg(windows)]
pub(crate) fn show_without_activation(window: &tauri::WebviewWindow<tauri::Wry>) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{IsWindowVisible, ShowWindow, SW_SHOWNOACTIVATE};

    let Some(hwnd) = overlay_hwnd(window) else {
        return false;
    };

    // The raw show below deliberately avoids activation, but Tao cannot observe that visibility
    // change and therefore does not run its normal undecorated-frame refresh. Re-run Tao's frame
    // calculation while its WM_NCCALCSIZE handler and decoration state are available.
    if let Err(error) = refresh_undecorated_frame(hwnd) {
        crate::log_info!(
            "windowstyle",
            "frame_refresh_failed",
            "undecorated window frame refresh failed before no-activate show",
            label = window.label(),
            error = format!("{error:#x}")
        );
    } else {
        log_native_window_style!(window, "after_no_activate_frame_refresh");
    }

    unsafe {
        // The return value is the previous visibility, not an error.
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        IsWindowVisible(hwnd).as_bool()
    }
}

#[cfg(windows)]
fn refresh_undecorated_frame(hwnd: windows::Win32::Foundation::HWND) -> Result<(), u32> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    };

    unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .map_err(|error| error.code().0 as u32)
}

/// Counterpart of `show_without_activation`. Tauri/tao keeps its own visibility flag and skips `hide()` when that
/// flag already says hidden; a raw `ShowWindow` show never updates it, so `window.hide()` would do nothing
/// (RCA 2026-12-09: the timers strip stayed on screen). Hide with the same raw call.
#[cfg(windows)]
pub(crate) fn hide_without_activation(window: &tauri::WebviewWindow<tauri::Wry>) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};

    if let Some(hwnd) = overlay_hwnd(window) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn hide_without_activation(window: &tauri::WebviewWindow<tauri::Wry>) {
    let _ = window.hide();
}

/// Non-Windows builds have no foreground race to avoid; keep the plain show.
#[cfg(not(windows))]
pub(crate) fn show_without_activation(window: &tauri::WebviewWindow<tauri::Wry>) -> bool {
    window.show().is_ok()
}

#[cfg(windows)]
fn raise_overlay_without_activation(window: &tauri::WebviewWindow<tauri::Wry>) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    let Some(hwnd) = overlay_hwnd(window) else {
        return false;
    };
    // Keep the mapped transparent HWND above other topmost windows without activating it.
    unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        )
        .is_ok()
    }
}

fn build_overlay_window(app: &mut tauri::App<tauri::Wry>) -> Option<OverlayWindowBundle> {
    let spec = overlay::overlay_window_spec();
    let window = match tauri::WebviewWindowBuilder::new(
        app,
        spec.label,
        tauri::WebviewUrl::App(spec.url.into()),
    )
    .transparent(spec.transparent)
    .decorations(spec.decorations)
    .always_on_top(spec.always_on_top)
    .skip_taskbar(spec.skip_taskbar)
    .focusable(spec.focusable)
    .focused(spec.focused)
    .shadow(spec.shadow)
    .resizable(spec.resizable)
    .visible(spec.visible)
    .additional_browser_args(WEBVIEW2_BROWSER_ARGS)
    .inner_size(
        f64::from(overlay::WINDOW_LOGICAL.0),
        f64::from(overlay::WINDOW_LOGICAL.1),
    )
    .build()
    {
        Ok(window) => window,
        Err(error) => {
            crate::log_warn!("overlay", "window_unavailable", format!("{error}"));
            return None;
        }
    };
    log_native_window_style!(&window, "overlay_after_build");

    if let Err(error) = overlay_capture_exclusion::apply(&window) {
        crate::log_warn!("overlay", "capture_exclusion_failed", error);
    }
    log_native_window_style!(&window, "overlay_after_capture_exclusion");

    // Placement is repeated before every content show; the first Windows mapping also needs a valid target.
    let _placement_succeeded = place_overlay_window(&window);
    log_native_window_style!(&window, "overlay_after_initial_placement");
    let mut visibility = overlay::OverlayVisibilityMachine::default();
    #[cfg(windows)]
    if !_placement_succeeded {
        crate::log_warn!(
            "overlay",
            "window_mapping_skipped",
            "overlay mapping skipped",
            reason = "PLACEMENT_UNAVAILABLE"
        );
        return None;
    }

    let ignore_cursor_result = window.set_ignore_cursor_events(spec.ignore_cursor_events);
    log_native_window_style!(&window, "overlay_after_set_ignore_cursor_events");
    if let Err(error) = ignore_cursor_result {
        crate::log_warn!("overlay", "click_through_unavailable", format!("{error}"));
        #[cfg(windows)]
        return None;
    }

    #[cfg(windows)]
    {
        let action = visibility.request(overlay::OverlayVisibilityRequest::MapAtStartup);
        if action != overlay::OverlayVisibilityAction::MapWindow {
            crate::log_warn!(
                "overlay",
                "window_mapping_skipped",
                "overlay mapping skipped",
                reason = "INVALID_WINDOW_STATE"
            );
            return None;
        }
        let has_no_activate_style = overlay_has_no_activate_style(&window);
        log_native_window_style!(&window, "overlay_after_no_activate_style_check");
        if !has_no_activate_style {
            visibility.complete(action, false);
            crate::log_warn!(
                "overlay",
                "no_activate_unavailable",
                "overlay mapping skipped",
                reason = "WS_EX_NOACTIVATE_MISSING"
            );
            return None;
        }
        let shown_without_activation = show_without_activation(&window);
        log_native_window_style!(&window, "overlay_after_show_without_activation");
        let failure = if !shown_without_activation {
            Some("SHOW_FAILED")
        } else if !window.is_visible().unwrap_or(false) {
            Some("NOT_VISIBLE_AFTER_SHOW")
        } else if !overlay_has_no_activate_style(&window) {
            Some("WS_EX_NOACTIVATE_LOST")
        } else {
            None
        };
        if let Some(reason) = failure {
            visibility.complete(action, false);
            crate::log_warn!(
                "overlay",
                "window_map_failed",
                "overlay mapping failed",
                reason = reason
            );
            return None;
        }
        if overlay_is_foreground(&window) {
            // At app start Windows may hand the foreground to our newest window. That is not a
            // reason to give up on banners; record it so the live log shows it.
            crate::log_info!(
                "overlay",
                "mapped_while_foreground",
                "overlay mapped while it was the foreground window"
            );
        }
        visibility.complete(action, true);
        crate::log_info!(
            "overlay",
            "window_mapped",
            "overlay mapped once with no activation",
            no_activate = true,
            focused = false,
            focusable = false
        );
    }

    Some(OverlayWindowBundle { window, visibility })
}

#[cfg(windows)]
fn emit_overlay_content_visibility(window: &tauri::WebviewWindow<tauri::Wry>, visible: bool) {
    if TauriEmitter::emit(
        window,
        "overlay://content-visibility",
        serde_json::json!({ "visible": visible }),
    )
    .is_err()
    {
        crate::log_warn!(
            "overlay",
            "content_visibility_ack_failed",
            "renderer visibility acknowledgement failed",
            content_visible = visible
        );
    }
}

#[cfg(windows)]
static OVERLAY_VISIBILITY_DIAGNOSTIC_SHOWS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

#[cfg(windows)]
fn reserve_overlay_visibility_diagnostic() -> Option<usize> {
    use std::sync::atomic::Ordering;

    OVERLAY_VISIBILITY_DIAGNOSTIC_SHOWS
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
            (count < 20).then_some(count + 1)
        })
        .ok()
        .map(|count| count + 1)
}

#[cfg(windows)]
fn window_is_topmost(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TOPMOST};

    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

#[cfg(windows)]
fn overlay_window_above_description(hwnd: windows::Win32::Foundation::HWND) -> String {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetWindow, GetWindowThreadProcessId, GW_HWNDPREV,
    };

    let above = match unsafe { GetWindow(hwnd, GW_HWNDPREV) } {
        Ok(above) => above,
        Err(_) => return "unavailable".to_owned(),
    };
    if above == HWND::default() {
        return "none".to_owned();
    }

    let topmost = window_is_topmost(above);
    let mut process_id = 0u32;
    unsafe {
        GetWindowThreadProcessId(above, Some(&mut process_id));
    }
    if process_id != std::process::id() {
        return format!("other,topmost={topmost}");
    }

    let mut class_name = [0u16; 128];
    let length = unsafe { GetClassNameW(above, &mut class_name) }.max(0) as usize;
    let class_name = if length == 0 {
        "unknown".to_owned()
    } else {
        String::from_utf16_lossy(&class_name[..length])
    };
    format!("own:{class_name},topmost={topmost}")
}

#[cfg(windows)]
fn overlay_visible_topmost_rank(target: windows::Win32::Foundation::HWND) -> Option<usize> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetTopWindow, GetWindow, IsWindowVisible, GW_HWNDNEXT,
    };

    let mut current = unsafe { GetTopWindow(None).ok() }?;
    let mut rank = 0usize;
    // A broken z-order chain must not turn diagnostics into an unbounded walk.
    for _ in 0..4096 {
        if unsafe { IsWindowVisible(current) }.as_bool() && window_is_topmost(current) {
            rank += 1;
            if current == target {
                return Some(rank);
            }
        }
        current = match unsafe { GetWindow(current, GW_HWNDNEXT) } {
            Ok(next) if next != windows::Win32::Foundation::HWND::default() => next,
            _ => break,
        };
    }
    None
}

#[cfg(windows)]
fn log_overlay_visibility_snapshot(
    window: &tauri::WebviewWindow<tauri::Wry>,
    sample: usize,
    at: &'static str,
) {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowLongPtrW, IsWindowVisible, GWL_EXSTYLE, WS_EX_NOACTIVATE,
    };

    let Some(hwnd) = overlay_hwnd(window) else {
        crate::log_info!(
            "overlay",
            "visibility_snapshot",
            format!(
                "sample={sample} at={at} visible=unknown cloaked=unknown foreground=unknown visible_topmost_rank=unknown above=unknown no_activate=unknown"
            )
        );
        return;
    };
    let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
    let foreground = unsafe { GetForegroundWindow() } == hwnd;
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    let no_activate = ex_style & WS_EX_NOACTIVATE.0 != 0;
    let mut cloaked_value = 0u32;
    let cloaked = if unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked_value as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    }
    .is_ok()
    {
        if cloaked_value == 0 {
            "false"
        } else {
            "true"
        }
    } else {
        "unknown"
    };
    let rank = overlay_visible_topmost_rank(hwnd)
        .map(|value| value.to_string())
        .unwrap_or_else(|| "not_found".to_owned());
    let above = overlay_window_above_description(hwnd);

    crate::log_info!(
        "overlay",
        "visibility_snapshot",
        format!(
            "sample={sample} at={at} visible={visible} cloaked={cloaked} foreground={foreground} visible_topmost_rank={rank} above={above} no_activate={no_activate}"
        )
    );
}

#[cfg(windows)]
fn schedule_overlay_visibility_diagnostics(window: &tauri::WebviewWindow<tauri::Wry>) {
    let Some(sample) = reserve_overlay_visibility_diagnostic() else {
        return;
    };
    log_overlay_visibility_snapshot(window, sample, "content-show");

    let delayed_window = window.clone();
    if std::thread::Builder::new()
        .name("overlay-visibility-snapshot".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            log_overlay_visibility_snapshot(&delayed_window, sample, "content-show+500ms");
        })
        .is_err()
    {
        crate::log_warn!(
            "overlay",
            "visibility_snapshot_schedule_failed",
            "delayed visibility snapshot unavailable",
            sample = sample
        );
    }
}

/// Place the HUD strip at the monitor origin and size it to the monitor's physical width.
pub(crate) fn place_hud_window(
    window: &tauri::WebviewWindow<tauri::Wry>,
    layouts: &[(hud::HudModule, hud::HudModuleLayout); 6],
) -> bool {
    place_hud_window_with_card(
        window,
        layouts,
        layout::WidgetLayout {
            x_percent: 62.5,
            y_percent: 6.5,
            scale: 1.0,
        },
    )
}

pub(crate) fn place_hud_window_with_card(
    window: &tauri::WebviewWindow<tauri::Wry>,
    layouts: &[(hud::HudModule, hud::HudModuleLayout); 6],
    card: layout::WidgetLayout,
) -> bool {
    let monitor = match window.primary_monitor() {
        Ok(Some(monitor)) => monitor,
        Ok(None) | Err(_) => {
            crate::log_warn!("hud", "placement_unavailable", "HUD monitor unavailable");
            return false;
        }
    };
    let position = monitor.position();
    let size = monitor.size();
    let rect = hud::place_hud_window_with_card(
        &overlay::MonitorRect {
            x: position.x,
            y: position.y,
            w: size.width,
            h: size.height,
        },
        layouts,
        card,
    );
    let moved = window.set_position(tauri::PhysicalPosition::new(rect.x, rect.y));
    let sized = window.set_size(tauri::PhysicalSize::new(rect.w, rect.h));
    if moved.is_err() || sized.is_err() {
        crate::log_warn!("hud", "placement_failed", "HUD placement failed");
        return false;
    }
    true
}

fn build_hud_window(app: &mut tauri::App<tauri::Wry>) -> Option<tauri::WebviewWindow<tauri::Wry>> {
    #[cfg(any(feature = "lab", debug_assertions))]
    lab::initialize_saved(app.handle());
    let spec = hud::hud_window_spec();
    let window = match tauri::WebviewWindowBuilder::new(
        app,
        spec.label,
        tauri::WebviewUrl::App(spec.url.into()),
    )
    .transparent(spec.transparent)
    .decorations(spec.decorations)
    .always_on_top(spec.always_on_top)
    .skip_taskbar(spec.skip_taskbar)
    .focusable(spec.focusable)
    .focused(spec.focused)
    .shadow(spec.shadow)
    .resizable(spec.resizable)
    .visible(spec.visible)
    .additional_browser_args(WEBVIEW2_BROWSER_ARGS)
    .inner_size(1920.0, 108.0)
    .build()
    {
        Ok(window) => window,
        Err(_) => {
            crate::log_warn!("hud", "window_unavailable", "HUD window unavailable");
            return None;
        }
    };
    log_native_window_style!(&window, "hud_after_build");

    if let Err(error) = overlay_capture_exclusion::apply(&window) {
        crate::log_warn!("hud", "capture_exclusion_failed", error);
    }
    log_native_window_style!(&window, "hud_after_capture_exclusion");

    let layouts = hud::effective_hud_layouts();
    let _ = place_hud_window(&window, &layouts);
    log_native_window_style!(&window, "hud_after_initial_placement");
    let ignore_cursor_result = window.set_ignore_cursor_events(spec.ignore_cursor_events);
    log_native_window_style!(&window, "hud_after_set_ignore_cursor_events");
    if ignore_cursor_result.is_err() {
        let _ = window.hide();
        crate::log_warn!("hud", "click_through_unavailable", "HUD remains hidden");
    }
    Some(window)
}

fn build_timers_window(
    app: &mut tauri::App<tauri::Wry>,
) -> Option<tauri::WebviewWindow<tauri::Wry>> {
    let window = tauri::WebviewWindowBuilder::new(
        app,
        "timers",
        tauri::WebviewUrl::App("index.html?view=timers".into()),
    )
    .transparent(true)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focusable(false)
    .focused(false)
    .shadow(false)
    .resizable(false)
    .visible(false)
    .additional_browser_args(WEBVIEW2_BROWSER_ARGS)
    .inner_size(310.0, 59.0)
    .build()
    .map_err(|error| {
        crate::log_warn!("enemy_timers", "window_unavailable", format!("{error}"));
    })
    .ok()?;
    log_native_window_style!(&window, "timers_after_build");
    if let Err(error) = overlay_capture_exclusion::apply(&window) {
        crate::log_warn!("enemy_timers", "capture_exclusion_failed", error);
    }
    log_native_window_style!(&window, "timers_after_capture_exclusion");
    let ignore_cursor_result = window.set_ignore_cursor_events(false);
    log_native_window_style!(&window, "timers_after_set_ignore_cursor_events");
    if let Err(error) = ignore_cursor_result {
        crate::log_warn!(
            "enemy_timers",
            "pointer_input_unavailable",
            format!("{error}")
        );
        return None;
    }
    #[cfg(windows)]
    {
        let has_no_activate_style = overlay_has_no_activate_style(&window);
        log_native_window_style!(&window, "timers_after_no_activate_style_check");
        if !has_no_activate_style {
            crate::log_warn!(
                "enemy_timers",
                "no_activate_unavailable",
                "timer window stays hidden",
                reason = "WS_EX_NOACTIVATE_MISSING"
            );
            return None;
        }
    }
    Some(window)
}

/// Strip top edge in screen pixels (1080p): directly under the top bar's respawn readout, which ends near y 60
/// (TOPBAR-SPEC), so the strip is flush with the bar and never covers a dead hero's countdown.
const TIMERS_STRIP_TOP: i32 = 62;

fn place_timers_window(
    window: &tauri::WebviewWindow<tauri::Wry>,
    own_side: crate::hero_stats::counters::Side,
) -> bool {
    let Ok(Some(monitor)) = window.primary_monitor() else {
        return false;
    };
    let size = monitor.size();
    if size.width != 1920 || size.height != 1080 {
        return false;
    }
    let position = monitor.position();
    // Five compact hero groups fit below the portraits; top-bar and announcement bands stay clear.
    let enemy_left = own_side == crate::hero_stats::counters::Side::Dire;
    let x = position.x + if enemy_left { 545 } else { 1066 };
    window
        .set_position(tauri::PhysicalPosition::new(
            x,
            position.y + TIMERS_STRIP_TOP,
        ))
        .is_ok()
        && window.set_size(tauri::PhysicalSize::new(310, 59)).is_ok()
}

/// Clip the strip window to its button rectangles so every other pixel passes mouse input to the game.
/// Done once with a window region (no style toggling, which made the buttons flicker under the cursor).
#[cfg(windows)]
fn apply_timers_hit_region(window: &tauri::WebviewWindow<tauri::Wry>) -> bool {
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
    };

    let Some(hwnd) = overlay_hwnd(window) else {
        return false;
    };
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        for (left, top, right, bottom) in enemy_timers::strip_cell_rects() {
            let part = CreateRectRgn(left, top, right, bottom);
            let _ = CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
            let _ = DeleteObject(part.into());
        }
        // On success the system owns the region; do not delete it.
        SetWindowRgn(hwnd, Some(region), true) != 0
    }
}

#[cfg(not(windows))]
fn apply_timers_hit_region(_window: &tauri::WebviewWindow<tauri::Wry>) -> bool {
    true
}

/// Required sign-in (S4). Only with the `required-signin` flag: watch the shared output gate and, when
/// it closes, hide every player-facing output window at once; when it opens, bring the always-mapped
/// overlay back (the other surfaces show themselves on their next normal update). Reads one atomic
/// every 250 ms and never calls account code. Tray, Quit, intake and the updater are not touched.
fn start_output_gate_watcher(app: tauri::AppHandle<tauri::Wry>) {
    if !account_gate::gate_enabled() {
        return;
    }
    if let Err(error) = std::thread::Builder::new()
        .name("output-gate".into())
        .spawn(move || {
            let mut last_open = true;
            loop {
                if app.state::<AppState>().host.shutdown_started() {
                    break;
                }
                let now_open = output_gate::outputs_open();
                match output_gate::edge(last_open, now_open) {
                    output_gate::Edge::Closed => {
                        for label in output_gate::OUTPUT_WINDOW_LABELS {
                            if let Some(window) = app.get_webview_window(label) {
                                hide_without_activation(&window);
                            }
                        }
                        crate::log_info!(
                            "account",
                            "outputs_hidden",
                            "outputs hidden by the sign-in gate"
                        );
                    }
                    output_gate::Edge::Opened => {
                        if let Some(window) =
                            app.get_webview_window(overlay::overlay_window_spec().label)
                        {
                            if place_overlay_window(&window) {
                                let _ = show_without_activation(&window);
                            }
                        }
                        crate::log_info!(
                            "account",
                            "outputs_resumed",
                            "outputs resumed by the sign-in gate"
                        );
                    }
                    output_gate::Edge::Unchanged => {}
                }
                last_open = now_open;
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        })
    {
        crate::log_warn!(
            "account",
            "output_gate_watcher_unavailable",
            format!("{error}")
        );
    }
}

fn start_enemy_timers_window_worker(app: tauri::AppHandle<tauri::Wry>) {
    let worker_app = app.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("enemy-timers-window".into())
        .spawn(move || {
            let mut last_reason: Option<Option<&'static str>> = None;
            let mut region_applied = false;
            let mut placement_probe_logged = false;
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let state = worker_app.state::<AppState>();
                if state.host.shutdown_started() {
                    break;
                }
                let Some(window) = worker_app.get_webview_window("timers") else {
                    break;
                };
                let timer_intake = state.runtime.enemy_timer_clock();
                let visible = timer_intake.live
                    && timer_intake.fresh
                    && timer_intake.paused.is_some()
                    && timer_intake.epoch.is_some()
                    && state.enemy_timers.is_visible(&worker_app);
                let reason = state.enemy_timers.hidden_reason(&worker_app);
                if last_reason != Some(reason) {
                    last_reason = Some(reason);
                    crate::log_info!(
                        "enemy_timers",
                        "visibility_reason",
                        format!("{}", reason.unwrap_or("SHOWN"))
                    );
                }
                // Required sign-in (S4): the timer strip stays hidden while the output gate is closed.
                if !output_gate::outputs_open() {
                    hide_without_activation(&window);
                    continue;
                }
                if !visible {
                    hide_without_activation(&window);
                    continue;
                }
                let Some(own_side) = timer_intake.own_side else {
                    hide_without_activation(&window);
                    continue;
                };
                let placement_succeeded = place_timers_window(&window, own_side);
                if !placement_probe_logged {
                    log_native_window_style!(&window, "timers_after_initial_placement");
                    placement_probe_logged = true;
                }
                if !placement_succeeded {
                    crate::log_warn!(
                        "enemy_timers",
                        "placement_unavailable",
                        "timer strip stays hidden"
                    );
                    hide_without_activation(&window);
                    continue;
                }
                if !region_applied && apply_timers_hit_region(&window) {
                    region_applied = true;
                }
                if !window.is_visible().unwrap_or(false) && !show_without_activation(&window) {
                    crate::log_warn!("enemy_timers", "show_failed", "timer strip stays hidden");
                }
            }
        })
    {
        crate::log_warn!(
            "enemy_timers",
            "window_worker_unavailable",
            format!("{error}")
        );
    }
}

fn register_overlay_events(
    app: tauri::AppHandle<tauri::Wry>,
    window: Option<OverlayWindowBundle>,
    last_status: Arc<Mutex<Value>>,
    audition: commands::AuditionTracker,
) {
    #[cfg(windows)]
    let (visible_window, visibility_state) = match window {
        Some(bundle) => (Some(bundle.window), Arc::new(Mutex::new(bundle.visibility))),
        None => (
            None,
            Arc::new(Mutex::new(overlay::OverlayVisibilityMachine::default())),
        ),
    };
    #[cfg(not(windows))]
    let visible_window = window.map(|bundle| bundle.window);

    app.listen("overlay://visible", move |event| {
        let Ok(payload) = serde_json::from_str::<Value>(event.payload()) else {
            return;
        };
        let Some(values) = payload.as_object() else {
            return;
        };
        if values.len() != 1 {
            return;
        }
        let Some(visible) = values.get("visible").and_then(Value::as_bool) else {
            return;
        };
        // Required sign-in (S4): a closed output gate keeps overlay content hidden. One atomic read.
        let visible = visible && crate::output_gate::outputs_open();
        let Some(window) = visible_window.as_ref() else {
            if visible {
                crate::log_info!(
                    "overlay",
                    "show_skipped",
                    "overlay window show skipped",
                    reason = "WINDOW_UNAVAILABLE"
                );
            } else {
                #[cfg(windows)]
                crate::log_info!(
                    "overlay",
                    "content_hidden",
                    "overlay content hidden; window unavailable",
                    reason = "WINDOW_UNAVAILABLE"
                );
                #[cfg(not(windows))]
                crate::log_info!(
                    "overlay",
                    "hide_skipped",
                    "overlay window hide skipped",
                    reason = "WINDOW_UNAVAILABLE"
                );
            }
            return;
        };
        if !visible {
            #[cfg(windows)]
            {
                let action = visibility_state
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .request(overlay::OverlayVisibilityRequest::ContentHidden);
                if action == overlay::OverlayVisibilityAction::ClearContent {
                    emit_overlay_content_visibility(window, false);
                }
                crate::log_info!(
                    "overlay",
                    "content_hidden",
                    "overlay content is empty; transparent window remains mapped"
                );
            }
            #[cfg(not(windows))]
            {
                if let Err(error) = window.hide() {
                    crate::log_warn!("overlay", "hide_failed", format!("{error}"));
                    crate::log_info!(
                        "overlay",
                        "window_hide_failed",
                        "overlay window hide failed",
                        reason = "WINDOW_OPERATION_FAILED"
                    );
                } else {
                    crate::log_info!("overlay", "window_hidden", "overlay window hidden");
                }
            }
            return;
        }
        // Always place and verify click-through before the native raise/show operation.
        if !place_overlay_window(window) {
            #[cfg(windows)]
            {
                emit_overlay_content_visibility(window, false);
            }
            #[cfg(not(windows))]
            {
                let _ = window.hide();
            }
            crate::log_info!(
                "overlay",
                "show_skipped",
                "overlay window show skipped",
                reason = "PLACEMENT_UNAVAILABLE"
            );
            return;
        }
        if window.set_ignore_cursor_events(true).is_err() {
            #[cfg(windows)]
            {
                emit_overlay_content_visibility(window, false);
            }
            #[cfg(not(windows))]
            {
                let _ = window.hide();
            }
            crate::log_info!(
                "overlay",
                "show_skipped",
                "overlay window show skipped",
                reason = "CLICK_THROUGH_UNAVAILABLE"
            );
            return;
        }

        #[cfg(windows)]
        {
            let action = visibility_state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .request(overlay::OverlayVisibilityRequest::ContentShown);
            if action != overlay::OverlayVisibilityAction::RaiseWindow {
                emit_overlay_content_visibility(window, false);
                crate::log_info!(
                    "overlay",
                    "show_skipped",
                    "overlay content show skipped; keeping the failure closed",
                    reason = "WINDOW_NOT_MAPPED"
                );
                return;
            }
            if !overlay_has_no_activate_style(window) {
                visibility_state
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .complete(action, false);
                emit_overlay_content_visibility(window, false);
                crate::log_warn!(
                    "overlay",
                    "no_activate_lost",
                    "overlay no-activate style is missing"
                );
                crate::log_info!(
                    "overlay",
                    "content_show_failed",
                    "overlay content show failed",
                    reason = "WS_EX_NOACTIVATE_MISSING"
                );
                return;
            }
            if !window.is_visible().unwrap_or(false) {
                visibility_state
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .complete(action, false);
                emit_overlay_content_visibility(window, false);
                crate::log_warn!(
                    "overlay",
                    "window_map_lost",
                    "mapped overlay window is no longer visible"
                );
                crate::log_info!(
                    "overlay",
                    "content_show_failed",
                    "overlay content show failed",
                    reason = "WINDOW_NOT_MAPPED"
                );
                return;
            }
            if !raise_overlay_without_activation(window) {
                visibility_state
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .complete(action, false);
                emit_overlay_content_visibility(window, false);
                crate::log_warn!(
                    "overlay",
                    "zorder_reassert_failed",
                    "overlay raise failed",
                    reason = "SET_WINDOW_POS_FAILED"
                );
                crate::log_info!(
                    "overlay",
                    "content_show_failed",
                    "overlay content show failed",
                    reason = "ZORDER_REASSERT_FAILED"
                );
                return;
            }
            if overlay_is_foreground(window) {
                visibility_state
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .complete(action, false);
                emit_overlay_content_visibility(window, false);
                crate::log_warn!(
                    "overlay",
                    "activation_detected",
                    "overlay became the foreground window"
                );
                crate::log_info!(
                    "overlay",
                    "content_show_failed",
                    "overlay content show failed",
                    reason = "OVERLAY_FOREGROUND"
                );
                return;
            }
            visibility_state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .complete(action, true);
            emit_overlay_content_visibility(window, true);
            crate::log_info!("overlay", "content_shown", "overlay content is visible");
            schedule_overlay_visibility_diagnostics(window);
        }

        #[cfg(not(windows))]
        {
            if let Err(error) = window.show() {
                crate::log_warn!("overlay", "show_failed", format!("{error}"));
                let _ = window.hide();
                crate::log_info!(
                    "overlay",
                    "window_show_failed",
                    "overlay window show failed",
                    reason = "WINDOW_OPERATION_FAILED"
                );
                return;
            }
            if window.set_ignore_cursor_events(true).is_err() {
                let _ = window.hide();
                crate::log_warn!(
                    "overlay",
                    "click_through_failed",
                    "window hidden after failure"
                );
                crate::log_info!(
                    "overlay",
                    "window_show_failed",
                    "overlay window show failed",
                    reason = "CLICK_THROUGH_UNAVAILABLE"
                );
            } else {
                crate::log_info!("overlay", "window_shown", "overlay window shown");
            }
        }
    });

    let playback_audition = audition.clone();
    app.listen("playback://event", move |event| {
        if let Ok(payload) = serde_json::from_str::<Value>(event.payload()) {
            playback_audition.observe_playback(&payload);
        }
    });

    app.listen("overlay://video-diagnostic", move |event| {
        let Ok(payload) = serde_json::from_str::<Value>(event.payload()) else {
            return;
        };
        let Some(diagnostic) = overlay::parse_and_log_video_diagnostic(&payload, |diagnostic| {
            let event_type = diagnostic.event_type.as_deref().unwrap_or("unknown");
            match diagnostic.outcome {
                overlay::VideoDiagnosticOutcome::Started => crate::log_info!(
                    "overlay",
                    diagnostic.log_event_name(),
                    diagnostic.log_message(),
                    playback_id = diagnostic.playback_id.as_str(),
                    event_type = event_type,
                    reason_code = diagnostic.reason_code
                ),
                overlay::VideoDiagnosticOutcome::Failed => crate::log_info!(
                    "overlay",
                    diagnostic.log_event_name(),
                    diagnostic.log_message(),
                    playback_id = diagnostic.playback_id.as_str(),
                    event_type = event_type,
                    reason_code = diagnostic.reason_code,
                    error_code_known = diagnostic.error_code.is_some(),
                    error_code = diagnostic.error_code.unwrap_or_default()
                ),
            }
        }) else {
            return;
        };
        audition.observe_visual(diagnostic);
    });

    let ready_handle = app.clone();
    app.listen("overlay://ready", move |event| {
        let Ok(payload) = serde_json::from_str::<Value>(event.payload()) else {
            return;
        };
        if !payload.as_object().is_some_and(|values| values.is_empty()) {
            return;
        }
        let payload = intake::lock(&last_status).clone();
        if let Err(error) = ready_handle.emit("overlay://status", payload) {
            crate::log_warn!("overlay", "status_reply_failed", format!("{error}"));
        }
    });
}

fn start_overlay_status_mirror(
    app: tauri::AppHandle<tauri::Wry>,
    last_status: Arc<Mutex<Value>>,
    initial_status: Value,
) {
    let app_for_thread = app.clone();
    let last_for_thread = last_status.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("overlay-status-mirror".into())
        .spawn(move || {
            let mut previous = initial_status;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let state = app_for_thread.state::<AppState>();
                if state.host.shutdown_started() {
                    break;
                }
                let (media_state, reason) = state.host.media_status();
                let current = overlay::status_payload(media_state, reason);

                if current != previous {
                    previous = current.clone();
                    *intake::lock(&last_for_thread) = current.clone();
                    if let Err(error) = app_for_thread.emit("overlay://status", current) {
                        crate::log_warn!("overlay", "status_update_failed", format!("{error}"));
                    }
                }
            }
        })
    {
        crate::log_warn!("overlay", "status_mirror_unavailable", format!("{error}"));
    }
    // Deliver the current mirror once at startup. `overlay://ready` replays it
    // after the overlay webview has installed its listener.
    if let Err(error) = app.emit("overlay://status", intake::lock(&last_status).clone()) {
        crate::log_warn!(
            "overlay",
            "initial_status_update_failed",
            format!("{error}")
        );
    }
}

/// Closing the main (control) window hides it to the tray when the tray icon exists (owner request
/// 2026-11-19; see `tray.rs`); without a tray icon it ends the process. The hidden overlay window
/// must never keep the app alive.
fn closing_control_window_exits_app(label: &str) -> bool {
    label == "control"
}

#[cfg(test)]
mod window_close_tests {
    use super::closing_control_window_exits_app;

    #[test]
    fn only_the_control_window_close_ends_the_app() {
        assert!(closing_control_window_exits_app("control"));
        assert!(!closing_control_window_exits_app("overlay"));
        assert!(!closing_control_window_exits_app(""));
    }

    #[test]
    fn the_exit_path_logs_a_final_process_exit_line_after_shutdown() {
        let source = include_str!("lib.rs");
        let shutdown = source.rfind("host.shutdown();").unwrap();
        let line = source.rfind("\"process_exit\"").unwrap();
        assert!(line > shutdown);
    }

    #[test]
    fn the_control_window_label_matches_the_tauri_config() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert!(config["app"]["windows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|window| window["label"] == "control"));
    }
}

pub fn run() {
    initialize_logging();
    let app_version = version::AppVersion::current();
    let commit = app_version
        .git_commit
        .as_deref()
        .map(|value| value.chars().take(7).collect::<String>());
    crate::log_info!(
        "app",
        "started",
        "Kohbor started",
        version = app_version.version,
        commit = commit,
        profile = app_version.profile,
        demo = app_version.demo,
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH
    );
    let builder = tauri::Builder::default()
        .on_window_event(|window, event| {
            // Exit-path breadcrumbs (fixed strings only): a log that ends without any of these
            // means the process was terminated from outside, not closed by the app.
            match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    if closing_control_window_exits_app(window.label())
                        && window.app_handle().tray_by_id(tray::TRAY_ID).is_some()
                    {
                        api.prevent_close();
                        let _ = window.hide();
                        crate::log_info!(
                            "app",
                            "hidden_to_tray",
                            "control window hidden to the tray"
                        );
                        return;
                    }
                    crate::log_info!("app", "app_stopping", "window close requested");
                    logging::flush();
                    // The overlay is a second, hidden window: without an explicit exit it keeps
                    // the event loop (and the audio engine) alive after the control window closes.
                    if closing_control_window_exits_app(window.label()) {
                        window.app_handle().exit(0);
                    }
                }
                tauri::WindowEvent::Destroyed => {
                    let _ = window;
                    crate::log_info!("app", "app_stopping", "window destroyed");
                }
                _ => {}
            }
        })
        .register_asynchronous_uri_scheme_protocol("kohbor-media", commands::media_protocol_handler)
        .setup(|app| {
            let ping = app.handle().clone();
            diag::attach_event_loop(Box::new(move |answer| {
                ping.run_on_main_thread(answer).is_ok()
            }));
            diag::stage(diag::Stage::SetupBegin);
            // The control window title carries the version (and ` · LAB` in Lab builds) so the owner
            // can tell which exe is running; tauri.conf.json keeps the plain title as the fallback.
            // instance.rs finds the existing window by the title prefix for second-instance focus.
            if let Some(window) = app.get_webview_window("control") {
                let title = version::control_window_title(
                    version::AppVersion::current().version,
                    cfg!(feature = "lab"),
                );
                if window.set_title(&title).is_err() {
                    crate::log_warn!("app", "title_unavailable", "control window title not set");
                }
                if tray::install(app, &title).is_err() {
                    // Without a tray icon, closing the control window ends the process as before.
                    crate::log_warn!("app", "tray_unavailable", "tray icon not created");
                }
            }
            diag::stage(diag::Stage::Window);
            #[cfg(any(feature = "demo", debug_assertions))]
            diag::simulate_fault(diag::Stage::Window);
            let dir = data_dir(app).inspect_err(|_error| {
                crate::log_error!("app", "setup_failed", "APP_DATA_DIR_UNAVAILABLE");
            })?;
            let settings_dir = dir.clone();
            let booster_dir = dir.clone();
            let layout = layout::LayoutService::open(&dir);
            let orb_host = orb::host::OrbHost::open(&dir);
            let orb_prefs = orb_host.prefs();
            let mixer_dir = dir.clone();
            // Starts the mixer thread; originals left by an abnormal exit are restored before any command.
            let mixer_service = mixer::service::MixerService::start(move || {
                let mut mixer = mixer::Mixer::new(
                    mixer::platform_backend(),
                    Box::new(mixer::JsonOriginalStore::in_data_dir(&mixer_dir)),
                );
                let _ = mixer.configure(orb_prefs.slots, orb_prefs.focus_percent);
                mixer
            });
            // Load volume preferences before Host::start creates the audio engine.
            let audio_prefs = audio_prefs::AudioPrefsService::open(&dir);
            let show_hotkey = show_hotkey::Service::open(&dir);
            let ptt_hotkey = ptt_hotkey::Service::open(&dir);
            show_hotkey.watch_peer(ptt_hotkey.own_key());
            ptt_hotkey.watch_peer(show_hotkey.own_key());
            let objective_host = objectives::ObjectiveHost::open(&dir, &dir.join("logs"));
            let objective_wiring = objective_host.intake_wiring();
            // Account storage remains lazy so an unavailable account root or
            // provider cannot delay the independent local core startup.
            #[cfg(feature = "demo")]
            app.manage(account_host::DesktopAccountHost::new(settings_dir.clone()));
            let (runtime, objective_alert_receiver) =
                intake::Runtime::with_objectives(dir.clone(), objective_wiring);
            // Demo run only: write the GSI configuration to a throwaway folder under the demo data
            // dir, never the real Dota install, so the demo listener starts and a replay can feed it.
            #[cfg(any(feature = "demo", debug_assertions))]
            if let Some(root) =
                demo::gsi_game_root(std::env::var("KOHBOR_DEMO").ok().as_deref(), &dir)
            {
                runtime.set_game_root(root);
            }
            let sample = Arc::new(Mutex::new((
                Sample {
                    cpu_percent: None,
                    working_set_bytes: None,
                    process_count: None,
                },
                true,
            )));
            let emitter: Arc<dyn host::Emitter> = Arc::new(app.handle().clone());
            // Shipped announcer packs (DEC-BUILTIN-PACKS-20261130); absent in builds without them.
            let builtin_packs_dir = app
                .path()
                .resource_dir()
                .ok()
                .map(|resources| resources.join("builtin-packs"));
            let voice_dir = dir.clone();
            let warm_dir = dir.clone();
            diag::stage(diag::Stage::LocalServices);
            let host = host::Host::start(
                dir,
                builtin_packs_dir,
                runtime.clone(),
                sample.clone(),
                emitter,
            )
            .inspect_err(|_error| {
                crate::log_error!("app", "setup_failed", "HOST_SETUP_FAILED");
            })?;
            diag::stage(diag::Stage::Host);
            let voice = Arc::new(voice::host::VoiceHost::start_from_data_dir(
                voice_dir,
                ptt_hotkey.gate(),
                Some(host.voice_output()),
                Some(voice::live_context::intake_reader(runtime.shared.clone())),
                Some(enemy_timers::voice_bridge(
                    app.handle().clone(),
                    runtime.clone(),
                )),
            ));
            // UI-045: the orb window draws the passive voice ring from closed state names only
            // (no text, no level). A `null` payload means "show no ring".
            {
                let ring_app = app.handle().clone();
                voice.set_ring_sink(Box::new(move |signal| {
                    let _ = TauriEmitter::emit_to(
                        &ring_app,
                        orb::ORB_LABEL,
                        voice::ring::ORB_VOICE_EVENT,
                        signal,
                    );
                }));
            }
            // VOICE-006 C6 interface sounds: four short cues (a tone and three words) read from the app's
            // `interface-sfx` resource folder. A missing or unreadable file only silences that cue
            // (a closed status is logged); it never fails setup or a voice turn.
            voice.set_interface_sounds(
                voice::earcons::InterfaceSounds::load(
                    app.path()
                        .resource_dir()
                        .ok()
                        .map(|dir| dir.join("interface-sfx"))
                        .as_deref(),
                ),
                host.interface_output(),
            );
            // Consent already on at app start: load the speech and voice models now (silent STT
            // requests, one discarded TTS word, no microphone, no audio output) so the first press
            // and the first spoken answer are fast. Stub providers ignore it.
            if settings::voice_mic_consent(&warm_dir) {
                voice.warm_models();
            }
            let advice = voice.advice();
            host.set_advice_preempt(advice.handle());
            if let Some(hook) = voice.critical_preempt_hook() {
                host.set_turn_preempt(hook);
            }
            let hud_runtime = runtime.clone();
            let (initial_media_state, initial_reason) = host.media_status();
            let initial_overlay_status =
                overlay::status_payload(initial_media_state, initial_reason);
            let sink = sample.clone();
            if let Err(error) = std::thread::Builder::new()
                .name("resource-sampler".into())
                .spawn(move || {
                    let mut sampler = Sampler::new();
                    let mut throttle = Throttle::default();
                    let mut window = containment::ResourceWindow::default();
                    loop {
                        let s = sampler.sample();
                        let t = throttle.update(&s);
                        measure::perf::resource(s.cpu_percent, s.working_set_bytes);
                        *intake::lock(&sink) = (s, t);
                        if let Some(r) = window.push(&s, t) {
                            // Diagnostic only (owner request 2026-11-19): job-wide CPU against the
                            // 10% hard cap, to explain capture fps drops. Never used to admit work.
                            crate::log_info!(
                                "resources",
                                "summary",
                                "resource 30 second summary",
                                samples = r.samples,
                                cpu_missing = r.cpu_missing,
                                cpu_mean = r.cpu_mean,
                                cpu_max = r.cpu_max,
                                cpu_cap_percent = f64::from(containment::CPU_RATE_HARD_CAP) / 100.0,
                                near_cap_samples = r.near_cap_samples,
                                throttled_samples = r.throttled_samples,
                                working_set_mb_max = r.working_set_mb_max,
                                process_count_max = r.process_count_max
                            );
                        }
                        std::thread::sleep(std::time::Duration::from_secs(1));
                    }
                })
            {
                crate::log_warn!("resources", "sampler_unavailable", format!("{error}"));
            }
            let gsi_runtime = runtime.clone();
            let dead_mark_runtime = runtime.clone();
            diag::stage(diag::Stage::Voice);
            let gsi = capture_host::GsiView::new(move || {
                intake::lock(&gsi_runtime.shared).capture_gsi_snapshot_at(std::time::Instant::now())
            });
            let gsi = gsi.with_dead_mark_sink(move |keys, live_team, epoch| {
                dead_mark_runtime.mark_dead_topbar_heroes(keys, live_team, epoch);
            });
            let resource_sample = sample.clone();
            let resources = capture_host::ResourceView::new(move || {
                let (s, _) = *intake::lock(&resource_sample);
                capture_host::ResourceSample {
                    cpu_percent: s.cpu_percent,
                    working_set_bytes: s.working_set_bytes,
                }
            });
            capture_host::set_topbar_reader_enabled(runtime.topbar_reader_enabled());
            capture_host::start(app.handle().clone(), gsi, resources, settings_dir.clone());
            diag::stage(diag::Stage::Capture);
            // The reader exposes only the exact GSI screen and the fields needed by its gate.
            let draft_window_slot = hero_stats::host::DraftWindowSlot::default();
            let draft_runtime = runtime.clone();
            let hero_stats_host = hero_stats::host::HeroStatsHost::start(
                app.handle().clone(),
                draft_window_slot.clone(),
                &settings_dir,
                Arc::new(move || {
                    intake::lock(&draft_runtime.shared)
                        .draft_column_observation_at(std::time::Instant::now())
                }),
                Arc::new(capture_host::draft_bar_snapshot),
            );
            let benchmarks_prefs = hero_stats_host.prefs_get("control").ok();
            let benchmarks_on = benchmarks_prefs
                .as_ref()
                .map(|prefs| prefs.benchmarks_on)
                .unwrap_or(false);
            let benchmarks_bracket_on = benchmarks_prefs
                .as_ref()
                .map(|prefs| prefs.benchmarks_bracket_on)
                .unwrap_or(false);
            let benchmarks_host = hero_stats::benchmarks::BenchmarksHost::open(
                &settings_dir,
                benchmarks_on,
                benchmarks_bracket_on,
                hero_stats_host.benchmarks_transport(),
                hero_stats_host.benchmarks_hero_id_lookup(),
            );
            let steam_runtime = runtime.clone();
            // Keep replay analysis blocked through post-game; automatic analysis is allowed only
            // after the runtime returns to its no-match phase, as well as by manual request.
            let update_match_active: Arc<dyn Fn() -> bool + Send + Sync> = {
                let runtime = runtime.clone();
                Arc::new(move || {
                    matches!(
                        intake::lock(&runtime.shared).phase,
                        Some(
                            kohbor_gsi::admission::Phase::Draft
                                | kohbor_gsi::admission::Phase::Pregame
                                | kohbor_gsi::admission::Phase::Live
                                | kohbor_gsi::admission::Phase::PostGame
                        )
                    )
                })
            };
            let account_auth = account_supabase::SupabaseAuth::new(
                settings_dir.clone(),
                update_match_active.clone(),
            );
            let install_key = secrets::load_or_create(
                &settings_dir.join("install-key.bin"),
                || -> Option<Vec<u8>> { None },
            )
            .and_then(|bytes| bytes.try_into().ok());
            let analytics = analytics::AnalyticsService::open(
                &settings_dir,
                install_key,
                Arc::new(analytics::WinHttpTransport::default()),
            );
            let analytics_preferences = analytics.preferences().ok();
            let replay_auto_analyse = analytics_preferences
                .as_ref()
                .map(|preferences| preferences.auto_analyse)
                .unwrap_or(true);
            let replay_limits = analytics_preferences
                .as_ref()
                .map(|preferences| replay_library::ReplayLibraryLimits {
                    max_matches: preferences.keep_newest,
                    max_bytes: preferences.max_bytes,
                })
                .unwrap_or_default();
            let opendota = Arc::new(opendota::OpenDotaService::open(&settings_dir, install_key));
            let replay_fetch_enabled = settings::replay_auto_fetch_enabled(&settings_dir);
            let replay_auto_fetch = {
                let bundled_engine = {
                    let mut candidates = Vec::new();
                    if let Ok(resources) = app.path().resource_dir() {
                        candidates.push(resources.join("binaries").join("replay-engine-rs.exe"));
                        candidates.push(resources.join("replay-engine-rs.exe"));
                    }
                    if let Ok(executable) = std::env::current_exe() {
                        if let Some(directory) = executable.parent() {
                            candidates
                                .push(directory.join("binaries").join("replay-engine-rs.exe"));
                            candidates.push(directory.join("replay-engine-rs.exe"));
                        }
                    }
                    candidates.into_iter().find(|path| path.is_file())
                };
                let event_app = app.handle().clone();
                let library = replay_library::ReplayLibrary::open_with_auto_analyse(
                    settings_dir.join("replays"),
                    bundled_engine,
                    update_match_active.clone(),
                    Arc::new(move || {
                        let _ = event_app.emit(
                            replay_library::EVENT_NAME,
                            serde_json::json!({ "changed": true }),
                        );
                    }),
                    replay_limits,
                    replay_auto_analyse,
                );
                let fetcher = replay_autofetch::ReplayAutoFetch::open(
                    library.clone(),
                    opendota.clone(),
                    replay_fetch_enabled,
                    update_match_active.clone(),
                );
                app.manage(library);
                fetcher
            };
            app.manage(analytics);
            diag::stage(diag::Stage::DataServices);
            account_supabase::start_as_login_window(app, &account_auth);
            app.manage(account_auth.clone());
            app.manage(account_devices::start(&settings_dir, account_auth.clone()));
            account_support::init(app, &settings_dir, runtime.clone());
            account_auth.start_refresh_loop();
            let match_history = intake::lock(&runtime.shared).match_history();
            diag::stage(diag::Stage::Account);
            let news = news::NewsService::open(&settings_dir);
            news.start();
            // UPDATE-007: no request starts during a draft, a pre-game or a match.
            let gamedata_blocked: Arc<dyn Fn() -> bool + Send + Sync> = {
                let runtime = runtime.clone();
                Arc::new(move || gamedata_delivery::holds_back(intake::lock(&runtime.shared).phase))
            };
            let gamedata = gamedata_delivery::GameDataService::open(
                &settings_dir,
                app.path().resource_dir().ok().as_deref(),
                gamedata_blocked,
            );
            gamedata.start();
            // UPDATE-006: the cooldown table of the installed Dota build, when the build is known.
            gamedata.start_numbers(game_data::installed_game_build());
            app.manage(gamedata);
            measure::start(app, &settings_dir, runtime.clone());
            let replay_fetch_runtime = runtime.clone();
            app.manage(AppState {
                runtime,
                host,
                #[cfg(feature = "updater")]
                updater: update::UpdateController::new(
                    update::UPDATE_ENDPOINT,
                    update::UPDATE_PUBKEY,
                    update::plugin::PluginBackend::new(app.handle().clone()),
                    version::AppVersion::current().version,
                ),
                #[cfg(not(feature = "updater"))]
                updater: update::UpdateController::new(
                    update::UPDATE_ENDPOINT,
                    update::UPDATE_PUBKEY,
                    update::NullBackend,
                    version::AppVersion::current().version,
                ),
                match_active: update_match_active,
                settings_dir,
                audio_prefs,
                hotkeys: Mutex::new(hotkeys::Controller::default()),
                show_hotkey,
                ptt_hotkey,
                voice,
                advice,
                hud: Mutex::new(hud::Controller::default()),
                layout,
                audition: commands::AuditionTracker::default(),
                settings_gate: Mutex::new(()),
                sample,
                revision: AtomicU64::new(0),
                mixer: mixer_service,
                orb: orb_host,
                hero_stats: hero_stats_host,
                benchmarks: benchmarks_host,
                objectives: objective_host,
                enemy_timers: enemy_timers::EnemyTimersHost::default(),
                match_history,
                opendota,
                replay_auto_fetch,
                news,
            });
            // Windows are built only from here on. Building one pumps the message loop, so commands
            // from a window that already exists can run now; before `AppState` is managed they
            // would panic (tests/startup_order.rs).
            let overlay_window = build_overlay_window(app);
            let hud_window = build_hud_window(app);
            let _timers_window = build_timers_window(app);
            if let Some(window) = hero_stats::host::create_window(app) {
                let _ = draft_window_slot.set(window);
            }
            start_enemy_timers_window_worker(app.handle().clone());
            start_output_gate_watcher(app.handle().clone());
            app.state::<AppState>()
                .replay_auto_fetch
                .start(Arc::new(move || {
                    let shared = intake::lock(&replay_fetch_runtime.shared);
                    let epoch = shared.last_finished_match.as_ref()?.epoch;
                    shared.current_match_id_for_epoch(epoch)
                }));
            orb::host::register_critical_listener(app.handle());
            app.state::<AppState>().orb.start_if_enabled(app.handle());
            let hud_controller =
                hud::Controller::start(app.handle().clone(), hud_runtime, hud_window);
            *intake::lock(&app.state::<AppState>().hud) = hud_controller;
            commands::start_hotkeys(app.handle(), &app.state::<AppState>());
            show_hotkey::start(app.handle());
            ptt_hotkey::start(app.handle());
            steam::start_status_probe(app.handle().clone(), steam_runtime);
            let app_handle = app.handle().clone();
            let last_overlay_status = Arc::new(Mutex::new(initial_overlay_status.clone()));
            register_overlay_events(
                app_handle.clone(),
                overlay_window,
                last_overlay_status.clone(),
                app.state::<AppState>().audition.clone(),
            );
            start_overlay_status_mirror(app_handle, last_overlay_status, initial_overlay_status);
            objectives::start_alert_worker(app.handle().clone(), objective_alert_receiver);
            {
                let booster_app = app.handle().clone();
                booster::start(
                    &booster_dir,
                    Arc::new(move |pcm| {
                        let state = booster_app.state::<AppState>();
                        let receiver = state.host.try_play_booster_cue(pcm)?;
                        receiver
                            .recv_timeout(std::time::Duration::from_secs(1))
                            .ok()
                            .map(|outcome| outcome.as_str())
                    }),
                );
            }
            {
                let cue_app = app.handle().clone();
                risk_test_cue::start(
                    &booster_dir,
                    Arc::new(move |pcm| {
                        let state = cue_app.state::<AppState>();
                        let receiver = state.host.try_play_risk_test_cue(pcm)?;
                        receiver
                            .recv_timeout(std::time::Duration::from_secs(2))
                            .ok()
                            .map(|outcome| outcome.as_str())
                    }),
                );
            }
            #[cfg(any(feature = "lab", debug_assertions))]
            window_style_probe::start_startup_sweep(app.handle().clone());
            diag::stage(diag::Stage::SetupComplete);
            crate::log_info!("app", "setup_complete", "application setup completed");
            Ok(())
        });
    #[cfg(feature = "updater")]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(any(feature = "demo", feature = "lab", debug_assertions))]
    let builder = builder.invoke_handler(with_common_commands!(
        generate_handler_with_updater_commands;
        // COMMAND_REGISTRATION_DEV_BEGIN
            #[cfg(feature = "demo")]
            account_host::account_fake_native,
            commands::demo_trigger,
            lab::dev::lab_status,
            lab::dev::lab_describe,
            lab::dev::lab_last_trace,
            lab::dev::lab_export,
            lab::dev::lab_apply_edits,
            lab::dev::lab_replay,
            lab::dev::lab_layout_get,
            lab::dev::lab_layout_preview,
            lab::dev::lab_layout_apply,
            lab::dev::lab_layout_export,
            lab::dev::lab_hud_layout_get,
            lab::dev::lab_hud_layout_apply,
            lab::dev::lab_hud_layout_reset,
            lab::dev::lab_hud_preview,
            lab::dev::lab_reference_image,
            lab::dev::lab_match_recorder_status,
            lab::dev::lab_match_recorder_set,
            lab::dev::lab_match_recorder_open_folder,
            lab::dev::lab_ui_evidence_status,
            lab::dev::lab_ui_evidence_report,
            lab::dev::lab_ui_evidence_set,
            lab::dev::lab_ui_evidence_capture_now,
            lab::dev::lab_ui_evidence_open_folder,
            lab::dev::lab_ui_evidence_open_viewer,
            lab::dev::lab_ui_evidence_delete_run,
        // COMMAND_REGISTRATION_DEV_END
    ));
    #[cfg(not(any(feature = "demo", feature = "lab", debug_assertions)))]
    let builder = builder.invoke_handler(with_common_commands!(
        generate_handler_with_updater_commands;
    ));
    let app = builder.build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|handle, event| {
            if matches!(event, tauri::RunEvent::ExitRequested { .. }) {
                crate::log_info!("app", "app_stopping", "exit requested");
                logging::flush();
            }
            if matches!(event, tauri::RunEvent::Exit) {
                diag::stage(diag::Stage::Exiting);
                // One line before each step, flushed (bounded wait), so a hang on quit leaves the
                // name of the blocked step as the last `shutdown_step` line in the log.
                let mut step_index: u32 = 0;
                let mut shutdown_step = |step: &'static str| {
                    step_index += 1;
                    crate::log_info!(
                        "app",
                        "shutdown_step",
                        "shutdown step",
                        step = step,
                        index = step_index
                    );
                    logging::flush();
                };
                // First, so the footer of a recording in progress is written.
                #[cfg(feature = "lab")]
                {
                    shutdown_step("lab_match_recorder");
                    lab::match_recorder::service::shutdown();
                }
                shutdown_step("capture_host");
                capture_host::stop();
                crate::log_info!("app", "exit", "Kohbor is exiting");
                shutdown_step("analytics");
                handle.state::<analytics::AnalyticsService>().cancel_all();
                let state = handle.state::<AppState>();
                shutdown_step("supabase");
                handle.state::<account_supabase::SupabaseAuth>().shutdown();
                // Orb first (no new clicks), then put every touched audio session back (MEDIA-009).
                shutdown_step("orb");
                state.orb.stop_for_exit();
                shutdown_step("hero_stats");
                state.hero_stats.stop_for_exit();
                shutdown_step("opendota");
                state.opendota.stop_for_exit();
                shutdown_step("replay_auto_fetch");
                state.replay_auto_fetch.stop_for_exit();
                // Push-to-talk first (no new edges), then the voice worker, bounded: a stuck
                // worker is reported once and never holds the exit.
                shutdown_step("ptt_hotkey");
                state.ptt_hotkey.stop_for_exit();
                shutdown_step("voice");
                if state.voice.stop_for_exit(voice::worker::STOP_JOIN_BOUND)
                    == voice::worker::StopOutcome::TimedOut
                {
                    crate::log_warn!("app", "voice_stop_timed_out", "voice worker stop timed out");
                }
                shutdown_step("mixer");
                state.mixer.shutdown();
                // Signal only: joining the HUD thread could wait on a window call that the
                // exiting event loop never answers (app hang on quit, 2026-12-11).
                shutdown_step("hud");
                intake::lock(&state.hud).stop_for_exit();
                shutdown_step("hotkeys");
                intake::lock(&state.hotkeys).stop();
                shutdown_step("host");
                state.host.shutdown();
                crate::log_info!(
                    "app",
                    "shutdown_complete",
                    "shutdown complete",
                    steps = step_index
                );
                crate::log_info!("app", "process_exit", "all host threads stopped");
                logging::flush();
                diag::clean_exit();
            }
        }),
        Err(_error) => crate::log_error!("app", "build_failed", "TAURI_BUILD_FAILED"),
    }
    logging::flush();
}

#[cfg(test)]
mod containment_failure_tests {
    use super::{containment, start_with};
    use std::cell::{Cell, RefCell};

    const STEPS: [&str; 4] = ["create", "cpu-rate", "limits", "assign"];

    struct FakeBackend {
        fail_at: Option<&'static str>,
        calls: Vec<&'static str>,
    }

    impl FakeBackend {
        fn step(&mut self, name: &'static str) -> Result<(), ()> {
            self.calls.push(name);
            if self.fail_at == Some(name) {
                Err(())
            } else {
                Ok(())
            }
        }
    }

    impl containment::JobBackend for FakeBackend {
        fn create(&mut self) -> Result<(), ()> {
            self.step("create")
        }
        fn configure_cpu_rate(&mut self) -> Result<(), ()> {
            self.step("cpu-rate")
        }
        fn configure_limits(&mut self) -> Result<(), ()> {
            self.step("limits")
        }
        fn assign(&mut self) -> Result<(), ()> {
            self.step("assign")
        }
    }

    #[test]
    fn establishment_stops_at_each_failure() {
        for (index, stage) in STEPS.iter().copied().enumerate() {
            let mut backend = FakeBackend {
                fail_at: Some(stage),
                calls: vec![],
            };
            assert_eq!(containment::establish_with(&mut backend), Err(stage));
            assert_eq!(backend.calls, STEPS[..=index], "failure at {stage}");
        }
    }

    #[test]
    fn establishment_succeeds_in_order() {
        let mut backend = FakeBackend {
            fail_at: None,
            calls: vec![],
        };
        assert_eq!(containment::establish_with(&mut backend), Ok(()));
        assert_eq!(backend.calls, STEPS);
    }

    #[test]
    fn startup_reports_only_the_safe_failure_and_never_launches() {
        for stage in STEPS {
            let launches = Cell::new(0);
            let reports = RefCell::new(Vec::new());
            let code = start_with(
                || Err(stage),
                || launches.set(launches.get() + 1),
                |message| reports.borrow_mut().push(message.to_owned()),
            );
            assert_eq!(code, 1);
            assert_eq!(launches.get(), 0);
            assert_eq!(
                *reports.borrow(),
                [format!("CPU_CONTAINMENT_FAILED ({stage})")]
            );
        }
    }

    #[test]
    fn startup_launches_once_after_success_without_reporting() {
        let launches = Cell::new(0);
        let reports = Cell::new(0);
        let code = start_with(
            || Ok(()),
            || launches.set(launches.get() + 1),
            |_| reports.set(reports.get() + 1),
        );
        assert_eq!(code, 0);
        assert_eq!(launches.get(), 1);
        assert_eq!(reports.get(), 0);
    }

    #[test]
    fn backend_failures_prevent_startup_launch() {
        for stage in STEPS {
            let mut backend = FakeBackend {
                fail_at: Some(stage),
                calls: vec![],
            };
            let launches = Cell::new(0);
            let reports = RefCell::new(Vec::new());
            let code = start_with(
                || containment::establish_with(&mut backend),
                || launches.set(launches.get() + 1),
                |message| reports.borrow_mut().push(message.to_owned()),
            );
            assert_eq!(code, 1);
            assert_eq!(launches.get(), 0);
            assert_eq!(
                *reports.borrow(),
                [format!("CPU_CONTAINMENT_FAILED ({stage})")]
            );
        }
    }
}

mod demo;
mod lab;
mod overlay;
mod overlay_capture_exclusion;

#[cfg(test)]
mod webview_args_tests {
    #[test]
    fn overlay_and_control_windows_use_the_same_browser_args() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        assert_eq!(
            conf["app"]["windows"][0]["additionalBrowserArgs"].as_str(),
            Some(super::WEBVIEW2_BROWSER_ARGS)
        );
    }
}

#[cfg(test)]
mod no_activate_show_tests {
    /// Regression guard that the direct no-activate show refreshes the undecorated frame first.
    #[test]
    fn in_game_windows_are_mapped_without_activation() {
        let lib = include_str!("lib.rs");
        let hud = include_str!("hud.rs");
        // Each needle also appears once in this test, so the code itself must hold a second copy.
        assert!(lib.matches("ShowWindow(hwnd, SW_SHOWNOACTIVATE)").count() >= 2);
        let frame_refresh = lib
            .find("refresh_undecorated_frame(hwnd)")
            .expect("undecorated frame refresh before show");
        let no_activate_show = lib
            .find("ShowWindow(hwnd, SW_SHOWNOACTIVATE)")
            .expect("raw no-activate show");
        assert!(frame_refresh < no_activate_show);
        assert!(
            lib.matches("let shown_without_activation = show_without_activation(&window);")
                .count()
                >= 2,
            "overlay mapping must use the no-activate show"
        );
        assert!(
            lib.matches(
                "if !window.is_visible().unwrap_or(false) && !show_without_activation(&window) {"
            )
            .count()
                >= 2,
            "enemy timers must use the no-activate show"
        );
        assert!(hud.contains("if !crate::show_without_activation(window) {"));
        assert!(
            !hud.contains("window.show()"),
            "the HUD must not use the activating show"
        );
    }

    #[test]
    fn failed_frame_refresh_does_not_skip_the_raw_no_activate_show() {
        let lib = include_str!("lib.rs");
        let function_start = lib
            .find("pub(crate) fn show_without_activation")
            .expect("no-activate show function");
        let function_end = lib[function_start..]
            .find("fn refresh_undecorated_frame")
            .expect("frame refresh helper follows the show function");
        let show_function = &lib[function_start..function_start + function_end];
        let refresh_failure = show_function
            .find("if let Err(error) = refresh_undecorated_frame(hwnd)")
            .expect("frame refresh failure path");
        let raw_show = show_function
            .find("ShowWindow(hwnd, SW_SHOWNOACTIVATE)")
            .expect("raw no-activate show follows refresh");
        let failure_path = &show_function[refresh_failure..raw_show];

        assert!(failure_path.contains("crate::log_info!("));
        assert!(failure_path.contains("\"frame_refresh_failed\""));
        assert!(
            !failure_path.contains("return false"),
            "a refresh failure must continue to the raw no-activate show"
        );
    }
}

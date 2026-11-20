use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::Emitter;

const POLL_INTERVAL: Duration = Duration::from_millis(100);
const CLICK_SETTLE: Duration = Duration::from_millis(100);
const COUNTS_EVENT: &str = "orb-probe://counts";
const ACTIVATION_EVENT: &str = "orb-probe://activation";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Debug, Clone, Copy)]
struct HitTestGeometry {
    monitor: Rect,
    window: Rect,
    scale_factor: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ForegroundSample {
    hwnd: isize,
    process: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub(crate) struct ProbeCounts {
    clicks: u64,
    kept: u64,
    lost: u64,
    activations: u64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ProbeTarget {
    Orb,
    A,
    B,
    C,
}

impl ProbeTarget {
    fn as_str(self) -> &'static str {
        match self {
            Self::Orb => "orb",
            Self::A => "a",
            Self::B => "b",
            Self::C => "c",
        }
    }
}

impl Rect {
    fn contains(self, x: f64, y: f64) -> bool {
        x >= f64::from(self.x)
            && y >= f64::from(self.y)
            && x < f64::from(self.x.saturating_add(self.w))
            && y < f64::from(self.y.saturating_add(self.h))
    }
}

/// Convert the screen-space cursor to the window's logical canvas before hit testing.
/// The monitor edge guard is eight physical screen pixels on every edge.
fn probe_hit_test(cursor: (i32, i32), geometry: &HitTestGeometry, panel_open: bool) -> bool {
    let scale = geometry.scale_factor;
    let monitor = geometry.monitor;
    if !scale.is_finite()
        || scale <= 0.0
        || monitor.w <= 16
        || monitor.h <= 16
        || cursor.0 < monitor.x.saturating_add(8)
        || cursor.1 < monitor.y.saturating_add(8)
        || cursor.0 >= monitor.x.saturating_add(monitor.w).saturating_sub(8)
        || cursor.1 >= monitor.y.saturating_add(monitor.h).saturating_sub(8)
    {
        return false;
    }

    let logical_x = f64::from(cursor.0.saturating_sub(geometry.window.x)) / scale;
    let logical_y = f64::from(cursor.1.saturating_sub(geometry.window.y)) / scale;
    if !logical_x.is_finite() || !logical_y.is_finite() {
        return false;
    }

    let dx = logical_x - 34.0;
    let dy = logical_y - 230.0;
    let in_orb = dx * dx + dy * dy <= 26.0 * 26.0;
    let in_panel = panel_open
        && Rect {
            x: 72,
            y: 30,
            w: 300,
            h: 400,
        }
        .contains(logical_x, logical_y);
    in_orb || in_panel
}

fn kept_focus(
    before: Option<&ForegroundSample>,
    after: &ForegroundSample,
    after_100ms: &ForegroundSample,
    probe_hwnd: isize,
) -> bool {
    let Some(before) = before else {
        return false;
    };
    if before.process.trim().is_empty() || before.process.eq_ignore_ascii_case("unknown") {
        return false;
    }
    after.hwnd != probe_hwnd
        && after_100ms.hwnd != probe_hwnd
        && after.process.eq_ignore_ascii_case(&before.process)
        && after_100ms.process.eq_ignore_ascii_case(&before.process)
}

#[derive(Default)]
struct ProbeState {
    counts: ProbeCounts,
    last_hover: Option<ForegroundSample>,
    panel_open: bool,
    fail_closed_until_exit: bool,
    pending: VecDeque<PendingClick>,
}

struct PendingClick {
    number: u64,
    target: &'static str,
    before: Option<ForegroundSample>,
    after: ForegroundSample,
    probe_hwnd: isize,
    due: Instant,
}

#[derive(Default)]
pub(crate) struct Controller {
    window: Option<tauri::WebviewWindow<tauri::Wry>>,
    shared: Option<Arc<Mutex<ProbeState>>>,
    stop: Option<Arc<AtomicBool>>,
    join: Option<JoinHandle<()>>,
    last_counts: ProbeCounts,
}

impl Controller {
    #[cfg(windows)]
    pub(crate) fn start(
        &mut self,
        app: &tauri::AppHandle<tauri::Wry>,
        control: &tauri::WebviewWindow<tauri::Wry>,
    ) -> Result<ProbeCounts, String> {
        if self.shared.is_some() {
            return Ok(self.counts());
        }

        let placement = native::select_placement(control)?;
        let window = native::create_window(app, placement)?;
        let probe_hwnd = match native::window_hwnd(&window) {
            Some(hwnd) => hwnd,
            None => {
                let _ = window.destroy();
                return Err("ORB_PROBE_HWND_UNAVAILABLE".to_owned());
            }
        };
        let shared = Arc::new(Mutex::new(ProbeState::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_app = app.clone();
        let thread_window = window.clone();
        let thread_shared = shared.clone();
        let thread_stop = stop.clone();
        let geometry = placement.geometry;
        let join = match std::thread::Builder::new()
            .name("orb-probe-cursor".into())
            .spawn(move || {
                native::run_poller(
                    thread_app,
                    thread_window,
                    thread_shared,
                    thread_stop,
                    geometry,
                    probe_hwnd,
                )
            }) {
            Ok(join) => join,
            Err(error) => {
                let _ = window.destroy();
                return Err(format!("ORB_PROBE_THREAD_UNAVAILABLE ({error})"));
            }
        };

        self.last_counts = ProbeCounts::default();
        self.window = Some(window);
        self.shared = Some(shared);
        self.stop = Some(stop);
        self.join = Some(join);
        let counts = self.counts();
        emit_counts(app, &counts);
        crate::log_info!("orb_probe", "started", "orb focus probe started");
        Ok(counts)
    }

    #[cfg(not(windows))]
    pub(crate) fn start(
        &mut self,
        _app: &tauri::AppHandle<tauri::Wry>,
        _control: &tauri::WebviewWindow<tauri::Wry>,
    ) -> Result<ProbeCounts, String> {
        Err("ORB_PROBE_WINDOWS_ONLY".to_owned())
    }

    fn counts(&self) -> ProbeCounts {
        self.shared
            .as_ref()
            .map(|shared| crate::intake::lock(shared).counts)
            .unwrap_or(self.last_counts)
    }

    #[cfg(windows)]
    fn click(
        &mut self,
        app: &tauri::AppHandle<tauri::Wry>,
        target: ProbeTarget,
    ) -> Result<u64, String> {
        let shared = self
            .shared
            .as_ref()
            .cloned()
            .ok_or_else(|| "ORB_PROBE_NOT_RUNNING".to_owned())?;
        let probe_hwnd = self
            .window
            .as_ref()
            .and_then(native::window_hwnd)
            .ok_or_else(|| "ORB_PROBE_HWND_UNAVAILABLE".to_owned())?;
        let before = {
            let mut state = crate::intake::lock(&shared);
            match target {
                ProbeTarget::Orb => state.panel_open = !state.panel_open,
                ProbeTarget::A | ProbeTarget::B | ProbeTarget::C if !state.panel_open => {
                    return Err("ORB_PROBE_PANEL_CLOSED".to_owned());
                }
                ProbeTarget::A | ProbeTarget::B | ProbeTarget::C => {}
            }
            state.counts.clicks = state.counts.clicks.saturating_add(1);
            state.last_hover.clone()
        };
        let after = native::sample_foreground();
        let number = {
            let mut state = crate::intake::lock(&shared);
            let number = state.counts.clicks;
            state.pending.push_back(PendingClick {
                number,
                target: target.as_str(),
                before,
                after,
                probe_hwnd,
                due: Instant::now() + CLICK_SETTLE,
            });
            number
        };
        emit_counts(app, &self.counts());
        Ok(number)
    }

    #[cfg(not(windows))]
    fn click(
        &mut self,
        _app: &tauri::AppHandle<tauri::Wry>,
        _target: ProbeTarget,
    ) -> Result<u64, String> {
        Err("ORB_PROBE_WINDOWS_ONLY".to_owned())
    }

    pub(crate) fn stop(&mut self, app: &tauri::AppHandle<tauri::Wry>) -> ProbeCounts {
        let was_running = self.shared.is_some() || self.window.is_some() || self.join.is_some();
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::SeqCst);
        }
        if let Some(join) = self.join.take() {
            if join.join().is_err() {
                crate::log_warn!(
                    "orb_probe",
                    "thread_join_failed",
                    "orb probe poller did not join cleanly"
                );
            }
        }
        let counts = self.counts();
        if let Some(window) = self.window.take() {
            if window.destroy().is_err() {
                crate::log_warn!(
                    "orb_probe",
                    "window_destroy_failed",
                    "orb probe window could not be destroyed"
                );
            }
        }
        if was_running {
            crate::log_info!(
                "orb_probe",
                "summary",
                "orb focus probe summary",
                clicks = counts.clicks,
                kept = counts.kept,
                lost = counts.lost,
                activations = counts.activations
            );
            emit_counts(app, &counts);
        }
        self.last_counts = counts;
        self.shared = None;
        counts
    }
}

fn emit_counts(app: &tauri::AppHandle<tauri::Wry>, counts: &ProbeCounts) {
    if app.emit(COUNTS_EVENT, counts).is_err() {
        crate::log_warn!(
            "orb_probe",
            "counts_emit_failed",
            "orb probe counts event unavailable"
        );
    }
}

#[tauri::command]
pub(crate) async fn orb_probe_start(
    app: tauri::AppHandle<tauri::Wry>,
    window: tauri::WebviewWindow<tauri::Wry>,
    state: tauri::State<'_, crate::AppState>,
) -> Result<ProbeCounts, String> {
    require_lab_window(&window, "control")?;
    crate::intake::lock(&state.orb_probe).start(&app, &window)
}

#[tauri::command]
pub(crate) async fn orb_probe_stop(
    app: tauri::AppHandle<tauri::Wry>,
    window: tauri::WebviewWindow<tauri::Wry>,
    state: tauri::State<'_, crate::AppState>,
) -> Result<ProbeCounts, String> {
    require_lab_window(&window, "control")?;
    Ok(crate::intake::lock(&state.orb_probe).stop(&app))
}

#[tauri::command]
pub(crate) async fn orb_probe_click(
    app: tauri::AppHandle<tauri::Wry>,
    window: tauri::WebviewWindow<tauri::Wry>,
    state: tauri::State<'_, crate::AppState>,
    target: ProbeTarget,
) -> Result<u64, String> {
    require_lab_window(&window, "orb-probe")?;
    crate::intake::lock(&state.orb_probe).click(&app, target)
}

fn require_lab_window(
    window: &tauri::WebviewWindow<tauri::Wry>,
    expected: &str,
) -> Result<(), String> {
    if !crate::lab::dev::enabled() {
        return Err("LAB_DISABLED".to_owned());
    }
    if window.label() != expected {
        return Err("ORB_PROBE_WRONG_WINDOW".to_owned());
    }
    Ok(())
}

#[cfg(windows)]
mod native {
    use super::{
        emit_counts, kept_focus, probe_hit_test, ForegroundSample, HitTestGeometry, PendingClick,
        ProbeState, Rect, ACTIVATION_EVENT, POLL_INTERVAL,
    };
    use std::collections::VecDeque;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;
    use tauri::Emitter;
    use windows::core::BOOL;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HWND, RECT};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
        GetWindowThreadProcessId, IsWindowVisible, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    #[derive(Clone, Copy)]
    pub(super) struct ProbePlacement {
        pub(super) geometry: HitTestGeometry,
    }

    pub(super) fn select_placement(
        control: &tauri::WebviewWindow<tauri::Wry>,
    ) -> Result<ProbePlacement, String> {
        let monitors = control
            .available_monitors()
            .map_err(|_| "ORB_PROBE_MONITORS_UNAVAILABLE".to_owned())?;
        let dota_rect = find_dota_window_rect();
        let selected = dota_rect
            .and_then(|rect| {
                let center_x =
                    ((i64::from(rect.x) + i64::from(rect.x.saturating_add(rect.w))) / 2) as i32;
                let center_y =
                    ((i64::from(rect.y) + i64::from(rect.y.saturating_add(rect.h))) / 2) as i32;
                monitors
                    .iter()
                    .find(|monitor| {
                        let position = monitor.position();
                        let size = monitor.size();
                        center_x >= position.x
                            && center_y >= position.y
                            && i64::from(center_x) < i64::from(position.x) + i64::from(size.width)
                            && i64::from(center_y) < i64::from(position.y) + i64::from(size.height)
                    })
                    .cloned()
            })
            .or_else(|| control.primary_monitor().ok().flatten())
            .ok_or_else(|| "ORB_PROBE_PRIMARY_MONITOR_UNAVAILABLE".to_owned())?;

        let position = selected.position();
        let size = selected.size();
        let scale_factor = selected.scale_factor();
        let (Some(width), Some(height)) = (
            i32::try_from(size.width).ok(),
            i32::try_from(size.height).ok(),
        ) else {
            return Err("ORB_PROBE_MONITOR_GEOMETRY_INVALID".to_owned());
        };
        if !scale_factor.is_finite() || scale_factor <= 0.0 || width <= 0 || height <= 0 {
            return Err("ORB_PROBE_MONITOR_GEOMETRY_INVALID".to_owned());
        }
        let window_height = (460.0 * scale_factor).round() as i32;
        let center_y = position
            .y
            .saturating_add((f64::from(height) * 0.30).round() as i32);
        let geometry = HitTestGeometry {
            monitor: Rect {
                x: position.x,
                y: position.y,
                w: width,
                h: height,
            },
            window: Rect {
                x: position.x,
                y: center_y.saturating_sub(window_height / 2),
                w: (380.0 * scale_factor).round() as i32,
                h: window_height,
            },
            scale_factor,
        };
        Ok(ProbePlacement { geometry })
    }

    pub(super) fn create_window(
        app: &tauri::AppHandle<tauri::Wry>,
        placement: ProbePlacement,
    ) -> Result<tauri::WebviewWindow<tauri::Wry>, String> {
        let window = tauri::WebviewWindowBuilder::new(
            app,
            "orb-probe",
            tauri::WebviewUrl::App("index.html?view=orb-probe".into()),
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
        .additional_browser_args(crate::WEBVIEW2_BROWSER_ARGS)
        .inner_size(380.0, 460.0)
        .build()
        .map_err(|_| "ORB_PROBE_WINDOW_CREATE_FAILED".to_owned())?;

        let configure = (|| {
            window
                .set_ignore_cursor_events(true)
                .map_err(|_| "ORB_PROBE_CLICK_THROUGH_UNAVAILABLE")?;
            window
                .set_size(tauri::LogicalSize::new(380.0, 460.0))
                .map_err(|_| "ORB_PROBE_SIZE_UNAVAILABLE")?;
            window
                .set_position(tauri::PhysicalPosition::new(
                    placement.geometry.window.x,
                    placement.geometry.window.y,
                ))
                .map_err(|_| "ORB_PROBE_POSITION_UNAVAILABLE")?;
            let hwnd =
                HWND(window_hwnd(&window).ok_or("ORB_PROBE_HWND_UNAVAILABLE")?
                    as *mut std::ffi::c_void);
            if !apply_no_activate_styles(hwnd) {
                return Err("ORB_PROBE_NO_ACTIVATE_STYLE_UNAVAILABLE");
            }
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                )
                .map_err(|_| "ORB_PROBE_RAISE_FAILED")?;
            }
            if !window.is_visible().unwrap_or(false) {
                return Err("ORB_PROBE_WINDOW_NOT_VISIBLE");
            }
            Ok(())
        })();
        if let Err(reason) = configure {
            let _ = window.set_ignore_cursor_events(true);
            let _ = window.destroy();
            return Err(reason.to_owned());
        }
        Ok(window)
    }

    fn apply_no_activate_styles(hwnd: HWND) -> bool {
        let required = WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0;
        unsafe {
            let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let desired = current | required;
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired as isize);
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & required == required
        }
    }

    pub(super) fn window_hwnd(window: &tauri::WebviewWindow<tauri::Wry>) -> Option<isize> {
        window.hwnd().ok().map(|hwnd| hwnd.0 as isize)
    }

    pub(super) fn sample_foreground() -> ForegroundSample {
        let hwnd = unsafe { GetForegroundWindow() };
        let process = process_name_for_window(hwnd).unwrap_or_else(|| "unknown".to_owned());
        ForegroundSample {
            hwnd: hwnd.0 as isize,
            process,
        }
    }

    fn process_name_for_window(hwnd: HWND) -> Option<String> {
        if hwnd.0.is_null() {
            return None;
        }
        let mut process_id = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(std::ptr::addr_of_mut!(process_id)));
        }
        process_name_for_pid(process_id)
    }

    fn process_name_for_pid(process_id: u32) -> Option<String> {
        if process_id == 0 {
            return None;
        }
        let process =
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()? };
        let mut path = [0u16; 32768];
        let mut length = path.len() as u32;
        let result = unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(path.as_mut_ptr()),
                &mut length,
            )
        };
        let _ = unsafe { CloseHandle(process) };
        result.ok()?;
        let image = OsString::from_wide(&path[..usize::try_from(length).ok()?]);
        std::path::Path::new(&image)
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
    }

    fn find_dota_window_rect() -> Option<Rect> {
        let mut found: Option<Rect> = None;
        let context = (&mut found as *mut Option<Rect>) as isize;
        let _ = unsafe {
            EnumWindows(
                Some(find_dota_window),
                windows::Win32::Foundation::LPARAM(context),
            )
        };
        found
    }

    unsafe extern "system" fn find_dota_window(
        hwnd: HWND,
        context: windows::Win32::Foundation::LPARAM,
    ) -> BOOL {
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return BOOL(1);
        }
        let Some(found) = (unsafe { (context.0 as *mut Option<Rect>).as_mut() }) else {
            return BOOL(0);
        };
        if process_name_for_window(hwnd).as_deref() != Some("dota2.exe") {
            return BOOL(1);
        }
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
            return BOOL(1);
        }
        let width = rect.right.saturating_sub(rect.left);
        let height = rect.bottom.saturating_sub(rect.top);
        if width <= 0 || height <= 0 {
            return BOOL(1);
        }
        *found = Some(Rect {
            x: rect.left,
            y: rect.top,
            w: width,
            h: height,
        });
        BOOL(0)
    }

    pub(super) fn run_poller(
        app: tauri::AppHandle<tauri::Wry>,
        window: tauri::WebviewWindow<tauri::Wry>,
        shared: Arc<Mutex<ProbeState>>,
        stop: Arc<AtomicBool>,
        geometry: HitTestGeometry,
        probe_hwnd: isize,
    ) {
        let mut was_probe_foreground = false;
        let mut click_through = true;
        loop {
            let stopping = stop.load(Ordering::SeqCst);
            if !stopping {
                poll_cursor(
                    &app,
                    &window,
                    &shared,
                    &stop,
                    geometry,
                    probe_hwnd,
                    &mut was_probe_foreground,
                    &mut click_through,
                );
            }
            finish_due_clicks(&app, &shared);
            let drained = crate::intake::lock(&shared).pending.is_empty();
            if stopping && drained {
                break;
            }
            let wait = crate::intake::lock(&shared)
                .pending
                .front()
                .map(|click| {
                    click
                        .due
                        .saturating_duration_since(Instant::now())
                        .min(POLL_INTERVAL)
                })
                .unwrap_or(POLL_INTERVAL);
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn poll_cursor(
        app: &tauri::AppHandle<tauri::Wry>,
        window: &tauri::WebviewWindow<tauri::Wry>,
        shared: &Arc<Mutex<ProbeState>>,
        stop: &Arc<AtomicBool>,
        geometry: HitTestGeometry,
        probe_hwnd: isize,
        was_probe_foreground: &mut bool,
        click_through: &mut bool,
    ) {
        let foreground = sample_foreground();
        let probe_foreground = foreground.hwnd == probe_hwnd;
        let mut activated = false;
        let cursor = cursor_position();
        let (_panel_open, failed_closed, inside_shape) = {
            let mut state = crate::intake::lock(shared);
            if let Some(cursor) = cursor {
                let inside = probe_hit_test(cursor, &geometry, state.panel_open);
                if inside && !probe_foreground {
                    state.last_hover = Some(foreground.clone());
                }
                if !inside && !probe_foreground {
                    state.fail_closed_until_exit = false;
                }
                if probe_foreground && !*was_probe_foreground {
                    state.counts.activations = state.counts.activations.saturating_add(1);
                    state.panel_open = false;
                    state.fail_closed_until_exit = true;
                    activated = true;
                }
                (state.panel_open, state.fail_closed_until_exit, inside)
            } else {
                (state.panel_open, state.fail_closed_until_exit, false)
            }
        };
        *was_probe_foreground = probe_foreground;
        if activated {
            crate::log_warn!(
                "orb_probe",
                "activation_detected",
                "orb probe became the foreground window",
                fg_process = foreground.process
            );
            let _ = app.emit(ACTIVATION_EVENT, true);
            let counts = crate::intake::lock(shared).counts;
            emit_counts(app, &counts);
        }

        let wants_hit_test = inside_shape && !failed_closed && !probe_foreground;
        let wants_click_through = !wants_hit_test;
        if wants_click_through != *click_through {
            if window
                .set_ignore_cursor_events(wants_click_through)
                .is_err()
            {
                let _ = window.set_ignore_cursor_events(true);
                *click_through = true;
                let _ = window.hide();
                stop.store(true, Ordering::SeqCst);
                crate::log_warn!(
                    "orb_probe",
                    "click_through_failed",
                    "orb probe hidden after click-through could not be guaranteed"
                );
                return;
            }
            *click_through = wants_click_through;
        }
        if probe_foreground && !*click_through {
            if window.set_ignore_cursor_events(true).is_err() {
                let _ = window.hide();
                stop.store(true, Ordering::SeqCst);
                crate::log_warn!(
                    "orb_probe",
                    "click_through_failed",
                    "orb probe hidden after activation and click-through failure"
                );
            }
            *click_through = true;
        }
    }

    fn cursor_position() -> Option<(i32, i32)> {
        let mut point = windows::Win32::Foundation::POINT::default();
        unsafe { GetCursorPos(&mut point).ok()? };
        Some((point.x, point.y))
    }

    fn finish_due_clicks(app: &tauri::AppHandle<tauri::Wry>, shared: &Arc<Mutex<ProbeState>>) {
        let now = Instant::now();
        let due: VecDeque<PendingClick> = {
            let mut state = crate::intake::lock(shared);
            let mut due = VecDeque::new();
            while state.pending.front().is_some_and(|click| click.due <= now) {
                if let Some(click) = state.pending.pop_front() {
                    due.push_back(click);
                }
            }
            due
        };
        for click in due {
            let after_100ms = sample_foreground();
            let kept = kept_focus(
                click.before.as_ref(),
                &click.after,
                &after_100ms,
                click.probe_hwnd,
            );
            let counts = {
                let mut state = crate::intake::lock(shared);
                if kept {
                    state.counts.kept = state.counts.kept.saturating_add(1);
                } else {
                    state.counts.lost = state.counts.lost.saturating_add(1);
                }
                state.counts
            };
            crate::log_info!(
                "orb_probe",
                "click",
                "orb probe click measured",
                n = click.number,
                target = click.target,
                fg_before_process = click
                    .before
                    .as_ref()
                    .map_or("unknown", |sample| sample.process.as_str()),
                fg_after_process = click.after.process,
                fg_after_100ms_process = after_100ms.process,
                kept_focus = kept
            );
            emit_counts(app, &counts);
        }
    }
}

#[cfg(feature = "lab")]
#[cfg(test)]
mod capability_tests {
    use serde_json::Value;

    #[test]
    fn orb_probe_capability_matches_the_minimum_event_permission() {
        let capability: Value =
            serde_json::from_str(include_str!("../capabilities/orb-probe.json"))
                .expect("orb probe capability JSON");
        assert_eq!(capability["windows"], serde_json::json!(["orb-probe"]));
        assert_eq!(
            capability["permissions"],
            serde_json::json!(["core:event:default"])
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{kept_focus, probe_hit_test, ForegroundSample, HitTestGeometry, Rect};

    fn geometry(scale_factor: f64) -> HitTestGeometry {
        let physical = |logical: f64| (logical * scale_factor).round() as i32;
        HitTestGeometry {
            monitor: Rect {
                x: 100,
                y: 50,
                w: 1000,
                h: 800,
            },
            window: Rect {
                x: 100,
                y: 50 + 240 - physical(230.0),
                w: physical(380.0),
                h: physical(460.0),
            },
            scale_factor,
        }
    }

    fn point(geometry: &HitTestGeometry, x: f64, y: f64) -> (i32, i32) {
        (
            geometry.window.x + (x * geometry.scale_factor).round() as i32,
            geometry.window.y + (y * geometry.scale_factor).round() as i32,
        )
    }

    fn sample(hwnd: isize, process: &str) -> ForegroundSample {
        ForegroundSample {
            hwnd,
            process: process.to_owned(),
        }
    }

    #[test]
    fn orb_probe_is_not_a_startup_window_in_any_build() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri config JSON");
        let windows = config["app"]["windows"]
            .as_array()
            .expect("configured windows");
        assert!(!windows.iter().any(|window| window["label"] == "orb-probe"));
    }

    #[test]
    fn orb_hit_test_accepts_the_circle_and_rejects_points_outside_it() {
        let geometry = geometry(1.0);
        assert!(probe_hit_test(
            point(&geometry, 34.0, 230.0),
            &geometry,
            false
        ));
        assert!(probe_hit_test(
            point(&geometry, 60.0, 230.0),
            &geometry,
            false
        ));
        assert!(!probe_hit_test(
            point(&geometry, 61.0, 230.0),
            &geometry,
            false
        ));
        assert!(!probe_hit_test(
            point(&geometry, 34.0, 201.0),
            &geometry,
            false
        ));
    }

    #[test]
    fn panel_hit_test_uses_its_rectangle_only_while_open() {
        let geometry = geometry(1.0);
        let center = point(&geometry, 222.0, 230.0);
        assert!(probe_hit_test(center, &geometry, true));
        assert!(!probe_hit_test(center, &geometry, false));
        assert!(!probe_hit_test(
            point(&geometry, 372.0, 230.0),
            &geometry,
            true
        ));
        assert!(!probe_hit_test(
            point(&geometry, 222.0, 430.0),
            &geometry,
            true
        ));
    }

    #[test]
    fn every_outer_monitor_edge_keeps_an_eight_physical_pixel_guard() {
        let geometry = geometry(1.0);
        assert!(!probe_hit_test((107, 290), &geometry, false));
        assert!(probe_hit_test((108, 290), &geometry, false));
        assert!(!probe_hit_test((1092, 290), &geometry, true));
        assert!(!probe_hit_test((134, 57), &geometry, false));
        assert!(!probe_hit_test((134, 842), &geometry, true));
    }

    #[test]
    fn hit_test_converts_physical_cursor_coordinates_at_dpi_scale() {
        let geometry = geometry(2.0);
        assert!(probe_hit_test(
            point(&geometry, 34.0, 230.0),
            &geometry,
            false
        ));
        assert!(probe_hit_test(
            point(&geometry, 222.0, 230.0),
            &geometry,
            true
        ));
        assert!(!probe_hit_test(
            point(&geometry, 61.0, 230.0),
            &geometry,
            false
        ));
    }

    #[test]
    fn invalid_dpi_scale_fails_closed() {
        let mut geometry = geometry(1.0);
        geometry.scale_factor = 0.0;
        assert!(!probe_hit_test((134, 290), &geometry, true));
        geometry.scale_factor = f64::NAN;
        assert!(!probe_hit_test((134, 290), &geometry, true));
    }

    #[test]
    fn kept_focus_requires_both_after_samples_to_match_the_pre_click_process() {
        let before = sample(10, "dota2.exe");
        assert!(kept_focus(
            Some(&before),
            &sample(10, "dota2.exe"),
            &sample(10, "dota2.exe"),
            99
        ));
    }

    #[test]
    fn kept_focus_fails_when_either_after_process_changes() {
        let before = sample(10, "dota2.exe");
        assert!(!kept_focus(
            Some(&before),
            &sample(11, "kohbor.exe"),
            &sample(10, "dota2.exe"),
            99
        ));
        assert!(!kept_focus(
            Some(&before),
            &sample(10, "dota2.exe"),
            &sample(11, "explorer.exe"),
            99
        ));
    }

    #[test]
    fn kept_focus_fails_when_either_after_window_is_the_probe() {
        let before = sample(10, "dota2.exe");
        assert!(!kept_focus(
            Some(&before),
            &sample(99, "kohbor.exe"),
            &sample(10, "dota2.exe"),
            99
        ));
        assert!(!kept_focus(
            Some(&before),
            &sample(10, "dota2.exe"),
            &sample(99, "kohbor.exe"),
            99
        ));
    }

    #[test]
    fn kept_focus_fails_when_the_before_sample_is_missing_or_unknown() {
        assert!(!kept_focus(
            None,
            &sample(10, "dota2.exe"),
            &sample(10, "dota2.exe"),
            99
        ));
        let unknown = sample(0, "unknown");
        assert!(!kept_focus(
            Some(&unknown),
            &sample(10, "unknown"),
            &sample(10, "unknown"),
            99
        ));
    }
}

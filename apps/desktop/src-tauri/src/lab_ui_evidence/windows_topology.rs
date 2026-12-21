//! Windows monitor and Dota-window topology adapter for LAB-003.
//!
//! The Tauri control-window lookup is supplied by W6b through `ComposedTopologySource`.

use super::model::Rect;
use super::topology::{ControlWindowFact, DotaWindowFact, QueryError, RawMonitor, TopologySource};
use std::collections::HashSet;
use windows::core::BOOL;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, ERROR_NO_MORE_FILES, ERROR_SUCCESS, HANDLE, HWND,
    LPARAM, RECT,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetLayeredWindowAttributes, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE,
    LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, MONITORINFOF_PRIMARY, WS_EX_LAYERED,
    WS_EX_TRANSPARENT,
};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WindowsMonitorSource;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WindowsDotaObservation {
    pub(crate) window: DotaWindowFact,
    pub(crate) foreground: Option<bool>,
    pub(crate) occluded: Option<bool>,
}

impl TopologySource for WindowsMonitorSource {
    fn monitors(&self) -> Result<Vec<RawMonitor>, QueryError> {
        let mut state = MonitorEnumeration {
            monitors: Vec::new(),
            failed: false,
        };
        // SAFETY: the callback is synchronous and `state` remains alive until enumeration returns.
        let result = unsafe {
            EnumDisplayMonitors(
                None,
                None,
                Some(enumerate_monitor),
                LPARAM((&mut state as *mut MonitorEnumeration) as isize),
            )
        };
        if !result.as_bool() || state.failed {
            return Err(QueryError);
        }
        Ok(state.monitors)
    }

    fn dota_window(&self) -> Result<DotaWindowFact, QueryError> {
        self.dota_observation()
            .map(|observation| observation.window)
    }

    fn control_window(&self) -> Result<ControlWindowFact, QueryError> {
        Err(QueryError)
    }
}

impl WindowsMonitorSource {
    /// Read process, top-level-window, foreground, and rectangle-occlusion facts without reading
    /// a title or pixel. W6b can copy the nullable fields into its host facts.
    pub(crate) fn dota_observation(&self) -> Result<WindowsDotaObservation, QueryError> {
        let process_ids = dota_process_ids()?;
        if process_ids.is_empty() {
            return Ok(WindowsDotaObservation {
                window: DotaWindowFact::NotRunning,
                foreground: None,
                occluded: None,
            });
        }
        let mut state = WindowEnumeration {
            process_ids,
            best: None,
            failed: false,
        };
        // SAFETY: the callback is synchronous and `state` remains alive until enumeration returns.
        let result = unsafe {
            EnumWindows(
                Some(enumerate_dota_window),
                LPARAM((&mut state as *mut WindowEnumeration) as isize),
            )
        };
        if result.is_err() || state.failed {
            return Err(QueryError);
        }
        let Some((window, owner_pid, rect, _)) = state.best else {
            return Ok(WindowsDotaObservation {
                window: DotaWindowFact::NoVisibleWindow,
                foreground: None,
                occluded: None,
            });
        };
        // SAFETY: GetForegroundWindow takes no pointers and returns a borrowed live HWND value.
        let foreground_window = unsafe { GetForegroundWindow() };
        let foreground = (!foreground_window.0.is_null()).then_some(foreground_window == window);
        Ok(WindowsDotaObservation {
            window: DotaWindowFact::Visible(rect.clone()),
            foreground,
            occluded: window_occluded(window, owner_pid, &rect),
        })
    }
}

/// Composes the Win32 monitor/Dota probe with a host-owned control-window fact source.
pub(crate) struct ComposedTopologySource {
    pub(crate) windows: WindowsMonitorSource,
    pub(crate) control: Box<dyn Fn() -> Result<ControlWindowFact, QueryError> + Send + Sync>,
}

impl TopologySource for ComposedTopologySource {
    fn monitors(&self) -> Result<Vec<RawMonitor>, QueryError> {
        self.windows.monitors()
    }

    fn dota_window(&self) -> Result<DotaWindowFact, QueryError> {
        self.windows.dota_window()
    }

    fn control_window(&self) -> Result<ControlWindowFact, QueryError> {
        (self.control)()
    }
}

struct MonitorEnumeration {
    monitors: Vec<RawMonitor>,
    failed: bool,
}

unsafe extern "system" fn enumerate_monitor(
    monitor: HMONITOR,
    _dc: HDC,
    _clip: *mut RECT,
    data: LPARAM,
) -> BOOL {
    // SAFETY: `data` points to the stack-owned MonitorEnumeration passed by `monitors`.
    let state = unsafe { &mut *(data.0 as *mut MonitorEnumeration) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `monitor` is owned by the active enumeration and `info` is writable local storage.
    if !(unsafe { GetMonitorInfoW(monitor, &mut info) }).as_bool() {
        state.failed = true;
        return BOOL::from(false);
    }
    let Some(rect) = rect_from_win32(info.rcMonitor) else {
        state.failed = true;
        return BOOL::from(false);
    };
    let mut dpi_x = 0_u32;
    let mut dpi_y = 0_u32;
    // SAFETY: the monitor handle is valid during enumeration and both DPI outputs are local.
    let scale_factor =
        unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }
            .ok()
            .and_then(|()| (dpi_x > 0).then_some(f64::from(dpi_x) / 96.0));
    state.monitors.push(RawMonitor {
        rect,
        primary: Some(info.dwFlags & MONITORINFOF_PRIMARY != 0),
        scale_factor,
    });
    BOOL::from(true)
}

struct SnapshotGuard(HANDLE);

impl Drop for SnapshotGuard {
    fn drop(&mut self) {
        // SAFETY: this guard owns the process snapshot returned by CreateToolhelp32Snapshot.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn dota_process_ids() -> Result<HashSet<u32>, QueryError> {
    // SAFETY: the snapshot has no borrowed inputs and its handle is owned by SnapshotGuard.
    let snapshot =
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map_err(|_| QueryError)?;
    let snapshot = SnapshotGuard(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `snapshot` is valid and `entry` is writable local storage with dwSize initialized.
    if let Err(error) = unsafe { Process32FirstW(snapshot.0, &mut entry) } {
        return if (error.code().0 as u32 & 0xffff) == ERROR_NO_MORE_FILES.0 {
            Ok(HashSet::new())
        } else {
            Err(QueryError)
        };
    }
    let mut process_ids = HashSet::new();
    loop {
        let name_length = entry
            .szExeFile
            .iter()
            .position(|value| *value == 0)
            .unwrap_or(entry.szExeFile.len());
        if String::from_utf16_lossy(&entry.szExeFile[..name_length])
            .eq_ignore_ascii_case("dota2.exe")
        {
            process_ids.insert(entry.th32ProcessID);
        }
        // SAFETY: `snapshot` is valid and `entry` remains writable for the next process record.
        match unsafe { Process32NextW(snapshot.0, &mut entry) } {
            Ok(()) => {}
            Err(error) if (error.code().0 as u32 & 0xffff) == ERROR_NO_MORE_FILES.0 => break,
            Err(_) => return Err(QueryError),
        }
    }
    Ok(process_ids)
}

struct WindowEnumeration {
    process_ids: HashSet<u32>,
    best: Option<(HWND, u32, Rect, u64)>,
    failed: bool,
}

unsafe extern "system" fn enumerate_dota_window(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` points to the stack-owned WindowEnumeration passed by `dota_window`.
    let state = unsafe { &mut *(data.0 as *mut WindowEnumeration) };
    let mut process_id = 0_u32;
    // SAFETY: `hwnd` is supplied by EnumWindows and `process_id` is a writable local output.
    let thread_id = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process_id)) };
    if thread_id == 0 || !state.process_ids.contains(&process_id) {
        return BOOL::from(true);
    }
    // SAFETY: EnumWindows supplies a live top-level window handle for this callback.
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() || unsafe { IsIconic(hwnd) }.as_bool() {
        return BOOL::from(true);
    }
    let mut rect = RECT::default();
    // SAFETY: `hwnd` is live in this callback and `rect` is writable local storage.
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        state.failed = true;
        return BOOL::from(false);
    }
    let Some(rect) = rect_from_win32(rect) else {
        state.failed = true;
        return BOOL::from(false);
    };
    let Some(area) = u64::from(rect.width).checked_mul(u64::from(rect.height)) else {
        state.failed = true;
        return BOOL::from(false);
    };
    if state
        .best
        .as_ref()
        .is_none_or(|(_, _, _, best_area)| area > *best_area)
    {
        state.best = Some((hwnd, process_id, rect, area));
    }
    BOOL::from(true)
}

#[derive(Clone)]
struct WindowLayer {
    rect: Rect,
    visible: bool,
    iconic: bool,
    transparent: bool,
    click_through: bool,
    cloaked: bool,
    is_game: bool,
}

struct OcclusionEnumeration {
    game: HWND,
    crop: Rect,
    windows: Vec<WindowLayer>,
    found_game: bool,
    failed: bool,
}

fn window_occluded(game: HWND, owner_pid: u32, rect: &Rect) -> Option<bool> {
    let mut current_owner = 0_u32;
    // SAFETY: `game` is a borrowed HWND and `current_owner` is a writable local out-param.
    let thread_id = unsafe { GetWindowThreadProcessId(game, Some(&mut current_owner)) };
    if thread_id == 0 || current_owner != owner_pid {
        return None;
    }
    let mut state = OcclusionEnumeration {
        game,
        crop: rect.clone(),
        windows: Vec::new(),
        found_game: false,
        failed: false,
    };
    // SAFETY: the callback is synchronous and `state` remains alive until enumeration returns.
    let enumeration = unsafe {
        EnumWindows(
            Some(enumerate_occlusion_window),
            LPARAM((&mut state as *mut OcclusionEnumeration) as isize),
        )
    };
    let unexpected_enumeration_error = enumeration
        .as_ref()
        .err()
        .is_some_and(|error| error.code().0 != 0);
    if state.failed || !state.found_game || unexpected_enumeration_error {
        return None;
    }
    occluded_by_window_layers(&state.crop, &state.windows)
}

unsafe extern "system" fn enumerate_occlusion_window(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` points to the stack-owned OcclusionEnumeration passed by `window_occluded`.
    let state = unsafe { &mut *(data.0 as *mut OcclusionEnumeration) };
    let is_game = hwnd == state.game;
    match inspect_occlusion_window(hwnd, &state.crop, is_game) {
        Ok(Some(window)) => state.windows.push(window),
        Ok(None) => {}
        Err(()) => {
            state.failed = true;
            return BOOL::from(false);
        }
    }
    if is_game {
        state.found_game = true;
        // SAFETY: set the thread error slot so EnumWindows' false result for this deliberate stop
        // is distinguishable from a native enumeration failure.
        unsafe { SetLastError(ERROR_SUCCESS) };
        BOOL::from(false)
    } else {
        BOOL::from(true)
    }
}

fn inspect_occlusion_window(
    hwnd: HWND,
    crop: &Rect,
    is_game: bool,
) -> Result<Option<WindowLayer>, ()> {
    // SAFETY: `hwnd` is the current window supplied by EnumWindows.
    let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
    // SAFETY: `hwnd` is the current window supplied by EnumWindows.
    let iconic = unsafe { IsIconic(hwnd) }.as_bool();
    if !visible || iconic {
        return if is_game { Err(()) } else { Ok(None) };
    }
    let mut bounds = RECT::default();
    // SAFETY: `hwnd` is live for this synchronous callback and `bounds` is writable local storage.
    if unsafe { GetWindowRect(hwnd, &mut bounds) }.is_err() {
        return Err(());
    }
    let Some(rect) = rect_from_win32(bounds) else {
        return if is_game { Err(()) } else { Ok(None) };
    };
    if !is_game && !rects_intersect_more_than_one_pixel(crop, &rect) {
        return Ok(None);
    }
    let mut cloaked = 0_u32;
    // SAFETY: `hwnd` is live in this callback and `cloaked` is a writable DWORD-sized output.
    if unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    }
    .is_err()
    {
        return Err(());
    }
    if cloaked != 0 && !is_game {
        return Ok(None);
    }
    let mut transparent = false;
    let mut click_through = false;
    if !is_game && cloaked == 0 {
        // SAFETY: setting the current thread's scalar Win32 error slot uses no pointer.
        unsafe { SetLastError(ERROR_SUCCESS) };
        // SAFETY: `hwnd` is live in this callback and the style result is scalar.
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        // SAFETY: this immediately reads the current thread's Win32 error slot.
        if style == 0 && unsafe { GetLastError() } != ERROR_SUCCESS {
            return Err(());
        }
        let style = style as u32;
        click_through = style & WS_EX_TRANSPARENT.0 != 0;
        if style & WS_EX_LAYERED.0 != 0 {
            let mut alpha = 255_u8;
            let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS::default();
            // SAFETY: `hwnd` is live and alpha/flags are writable local outputs; no window text
            // or pixels are read.
            if unsafe { GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)) }
                .is_err()
            {
                return Err(());
            }
            transparent = flags.contains(LWA_ALPHA) && alpha == 0;
        }
    }
    Ok(Some(WindowLayer {
        rect,
        visible,
        iconic,
        transparent,
        click_through,
        cloaked: cloaked != 0,
        is_game,
    }))
}

fn rects_intersect_more_than_one_pixel(left: &Rect, right: &Rect) -> bool {
    let overlap_x = (i128::from(left.x) + i128::from(left.width))
        .min(i128::from(right.x) + i128::from(right.width))
        - i128::from(left.x).max(i128::from(right.x));
    let overlap_y = (i128::from(left.y) + i128::from(left.height))
        .min(i128::from(right.y) + i128::from(right.height))
        - i128::from(left.y).max(i128::from(right.y));
    overlap_x > 1 && overlap_y > 1
}

fn occluded_by_window_layers(crop: &Rect, windows: &[WindowLayer]) -> Option<bool> {
    if crop.width == 0 || crop.height == 0 {
        return None;
    }
    let game_index = windows.iter().position(|window| window.is_game)?;
    let game = windows.get(game_index)?;
    if !game.visible || game.iconic || game.cloaked || game.rect.width == 0 || game.rect.height == 0
    {
        return None;
    }
    Some(windows[..game_index].iter().any(|window| {
        window.visible
            && !window.iconic
            && !window.transparent
            && !window.click_through
            && !window.cloaked
            && rects_intersect_more_than_one_pixel(crop, &window.rect)
    }))
}

fn rect_from_win32(rect: RECT) -> Option<Rect> {
    let width = u32::try_from(i64::from(rect.right) - i64::from(rect.left)).ok()?;
    let height = u32::try_from(i64::from(rect.bottom) - i64::from(rect.top)).ok()?;
    (width > 0 && height > 0).then_some(Rect {
        x: i64::from(rect.left),
        y: i64::from(rect.top),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i64, y: i64, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn layer(rect: Rect, is_game: bool) -> WindowLayer {
        WindowLayer {
            rect,
            visible: true,
            iconic: false,
            transparent: false,
            click_through: false,
            cloaked: false,
            is_game,
        }
    }

    #[test]
    fn occlusion_marks_only_intersecting_windows_above_the_dota_window() {
        let game = layer(rect(0, 0, 1920, 1080), true);
        let overlap = layer(rect(0, 1020, 1920, 60), false);
        let away = layer(rect(2000, 0, 500, 500), false);
        let crop = rect(0, 800, 280, 280);
        assert_eq!(
            occluded_by_window_layers(&crop, &[overlap.clone(), away, game.clone()]),
            Some(true)
        );
        assert_eq!(
            occluded_by_window_layers(&crop, &[game, overlap]),
            Some(false)
        );
    }

    #[test]
    fn unknown_or_transparent_occluders_do_not_claim_occlusion() {
        let crop = rect(0, 800, 280, 280);
        let game = layer(rect(0, 0, 1920, 1080), true);
        let mut transparent = layer(rect(0, 1020, 1920, 60), false);
        transparent.transparent = true;
        let mut click_through = layer(rect(0, 1020, 1920, 60), false);
        click_through.click_through = true;
        assert_eq!(
            occluded_by_window_layers(&crop, &[transparent.clone(), click_through, game.clone()]),
            Some(false)
        );
        assert_eq!(occluded_by_window_layers(&crop, &[game]), Some(false));
        assert_eq!(occluded_by_window_layers(&crop, &[transparent]), None);
    }

    #[test]
    #[ignore = "requires a real Windows display topology"]
    fn monitor_smoke_has_nonempty_rectangles_without_reporting_names() {
        let monitors = WindowsMonitorSource.monitors().expect("enumerate monitors");
        assert!(!monitors.is_empty());
        assert!(monitors
            .iter()
            .all(|monitor| monitor.rect.width > 0 && monitor.rect.height > 0));
    }
}

#[derive(Debug, PartialEq, Eq)]
struct DecodedStyle {
    style_flags: Vec<&'static str>,
    ex_style_flags: Vec<&'static str>,
}

const STYLE_FLAGS: &[(u32, &str)] = &[
    (0x8000_0000, "WS_POPUP"),
    (0x00C0_0000, "WS_CAPTION"),
    (0x0008_0000, "WS_SYSMENU"),
    (0x0004_0000, "WS_THICKFRAME"),
    (0x0002_0000, "WS_MINIMIZEBOX"),
    (0x0001_0000, "WS_MAXIMIZEBOX"),
    (0x1000_0000, "WS_VISIBLE"),
    (0x0400_0000, "WS_CLIPSIBLINGS"),
];

const EX_STYLE_FLAGS: &[(u32, &str)] = &[
    (0x0000_0080, "WS_EX_TOOLWINDOW"),
    (0x0000_0008, "WS_EX_TOPMOST"),
    (0x0008_0000, "WS_EX_LAYERED"),
    (0x0000_0020, "WS_EX_TRANSPARENT"),
    (0x0800_0000, "WS_EX_NOACTIVATE"),
    (0x0004_0000, "WS_EX_APPWINDOW"),
    (0x0000_0100, "WS_EX_WINDOWEDGE"),
];

#[cfg(test)]
const GEOMETRY_FIELDS: [&str; 16] = [
    "label",
    "step",
    "hwnd",
    "title",
    "class",
    "x",
    "y",
    "width",
    "height",
    "client_width",
    "client_height",
    "visible",
    "client_screen_x",
    "client_screen_y",
    "client_screen_right",
    "client_screen_bottom",
];

#[cfg(test)]
const STYLE_FIELDS: [&str; 15] = [
    "label",
    "step",
    "non_client_left",
    "non_client_top",
    "non_client_right",
    "non_client_bottom",
    "style",
    "style_flags",
    "ex_style",
    "ex_style_flags",
    "tauri_decorated",
    "dwm_extended_frame",
    "dwm_extended_frame_error",
    "dwm_caption_buttons",
    "dwm_caption_buttons_error",
];

#[cfg(test)]
const MONITOR_SNAPSHOT_FIELDS: [&str; 8] = [
    "step",
    "monitor_index",
    "primary",
    "x_px",
    "y_px",
    "width_px",
    "height_px",
    "scale_milli",
];

#[cfg(test)]
const MONITOR_SNAPSHOT_FAILED_FIELDS: [&str; 2] = ["step", "reason"];

fn decode_style(style: u32, ex_style: u32) -> DecodedStyle {
    DecodedStyle {
        style_flags: decode_flags(style, STYLE_FLAGS),
        ex_style_flags: decode_flags(ex_style, EX_STYLE_FLAGS),
    }
}

fn decode_flags(value: u32, flags: &[(u32, &'static str)]) -> Vec<&'static str> {
    flags
        .iter()
        .filter_map(|(mask, name)| (value & mask != 0).then_some(*name))
        .collect()
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RectEdges {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(any(windows, test))]
impl RectEdges {
    fn width(self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    fn height(self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }
}

#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
struct NonClientInsets {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(any(windows, test))]
fn non_client_insets(outer: RectEdges, client: RectEdges) -> NonClientInsets {
    NonClientInsets {
        left: client.left.saturating_sub(outer.left),
        top: client.top.saturating_sub(outer.top),
        right: outer.right.saturating_sub(client.right),
        bottom: outer.bottom.saturating_sub(client.bottom),
    }
}

#[cfg(windows)]
mod native {
    use super::{decode_style, non_client_insets, RectEdges};
    use std::{
        collections::HashSet,
        panic::{catch_unwind, AssertUnwindSafe},
        sync::{Mutex, OnceLock, TryLockError},
        thread,
        time::Duration,
    };
    use tauri::{AppHandle, Manager, Monitor, WebviewWindow, Wry};
    use windows::Win32::{
        Foundation::{GetLastError, SetLastError, POINT, RECT, WIN32_ERROR},
        Graphics::{
            Dwm::{
                DwmGetWindowAttribute, DWMWA_CAPTION_BUTTON_BOUNDS, DWMWA_EXTENDED_FRAME_BOUNDS,
            },
            Gdi::ClientToScreen,
        },
        UI::WindowsAndMessaging::{
            GetClassNameW, GetClientRect, GetWindowLongPtrW, GetWindowRect, IsWindowVisible,
            GWL_EXSTYLE, GWL_STYLE,
        },
    };

    static REPORTED_FAILURES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct MonitorSnapshot {
        monitor_index: usize,
        primary: bool,
        x_px: i32,
        y_px: i32,
        width_px: u32,
        height_px: u32,
        scale_milli: u32,
    }

    fn same_monitor(left: &Monitor, right: &Monitor) -> bool {
        left.name() == right.name()
            && left.position() == right.position()
            && left.size() == right.size()
            && (left.scale_factor() * 1000.0).round() == (right.scale_factor() * 1000.0).round()
    }

    fn monitor_snapshots(app: &AppHandle<Wry>) -> Result<Vec<MonitorSnapshot>, &'static str> {
        let mut monitors = app.available_monitors().map_err(|_| "api_error")?;
        let primary = app.primary_monitor().map_err(|_| "api_error")?;
        monitors.sort_by_key(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            (
                position.x,
                position.y,
                size.width,
                size.height,
                (monitor.scale_factor() * 1000.0).round() as u32,
            )
        });
        let primary_index = primary.as_ref().and_then(|primary| {
            monitors
                .iter()
                .position(|monitor| same_monitor(monitor, primary))
        });
        monitors
            .into_iter()
            .enumerate()
            .map(|(monitor_index, monitor)| {
                let scale = monitor.scale_factor() * 1000.0;
                if !scale.is_finite() || scale <= 0.0 {
                    return Err("bad_scale");
                }
                let position = monitor.position();
                let size = monitor.size();
                Ok(MonitorSnapshot {
                    monitor_index,
                    primary: primary_index == Some(monitor_index),
                    x_px: position.x,
                    y_px: position.y,
                    width_px: size.width,
                    height_px: size.height,
                    scale_milli: scale.round() as u32,
                })
            })
            .collect()
    }

    fn log_monitor_snapshots(
        app: &AppHandle<Wry>,
        step: &'static str,
        previous: &mut Option<Vec<MonitorSnapshot>>,
    ) {
        let snapshots = match monitor_snapshots(app) {
            Ok(snapshots) => snapshots,
            Err(reason) => {
                crate::log_info!(
                    "windowstyle",
                    "monitor_snapshot_failed",
                    "monitor topology snapshot failed",
                    step = step,
                    reason = reason
                );
                return;
            }
        };
        if snapshots.is_empty() || previous.as_ref() == Some(&snapshots) {
            return;
        }
        for snapshot in &snapshots {
            crate::log_info!(
                "windowstyle",
                "monitor_snapshot",
                "monitor topology snapshot",
                step = step,
                monitor_index = snapshot.monitor_index,
                primary = snapshot.primary,
                x_px = snapshot.x_px,
                y_px = snapshot.y_px,
                width_px = snapshot.width_px,
                height_px = snapshot.height_px,
                scale_milli = snapshot.scale_milli
            );
        }
        *previous = Some(snapshots);
    }

    pub(super) fn log_window(window: &WebviewWindow<Wry>, step: &'static str) {
        if catch_unwind(AssertUnwindSafe(|| log_window_inner(window, step))).is_err() {
            log_failure_once("<unavailable>", "probe_panicked", step, "PROBE_PANICKED");
        }
    }

    fn log_window_inner(window: &WebviewWindow<Wry>, step: &'static str) {
        let label = window.label();
        let title = window.title().ok();
        let decorated = window.is_decorated().ok();
        let title_available = title.is_some();
        let decorated_available = decorated.is_some();
        let Some(hwnd) = crate::overlay_hwnd(window) else {
            log_failure_once(label, "hwnd_unavailable", step, "HWND_UNAVAILABLE");
            return;
        };

        let mut failed_fields = Vec::new();
        let style = read_style(hwnd, GWL_STYLE, "style", &mut failed_fields);
        let ex_style = read_style(hwnd, GWL_EXSTYLE, "ex_style", &mut failed_fields);
        let decoded = style
            .zip(ex_style)
            .map(|(style, ex_style)| decode_style(style, ex_style));

        let mut class_buffer = [0u16; 256];
        unsafe { SetLastError(WIN32_ERROR(0)) };
        let class_length = unsafe { GetClassNameW(hwnd, &mut class_buffer) };
        let class_name = if class_length > 0 {
            Some(String::from_utf16_lossy(
                &class_buffer[..class_length as usize],
            ))
        } else {
            let error = unsafe { GetLastError() }.0;
            failed_fields.push(format!("class_name:{error:#x}"));
            None
        };

        let mut rect = RECT::default();
        let outer_rect = match unsafe { GetWindowRect(hwnd, &mut rect) } {
            Ok(()) => Some(rect_edges(rect)),
            Err(error) => {
                failed_fields.push(format!("outer_rect:{:#x}", error.code().0 as u32));
                None
            }
        };

        let mut client_rect = RECT::default();
        let client_rect = match unsafe { GetClientRect(hwnd, &mut client_rect) } {
            Ok(()) => Some(rect_edges(client_rect)),
            Err(error) => {
                failed_fields.push(format!("client_rect:{:#x}", error.code().0 as u32));
                None
            }
        };
        let client_screen_rect = client_rect.and_then(|rect| {
            let mut top_left = POINT {
                x: rect.left,
                y: rect.top,
            };
            let mut bottom_right = POINT {
                x: rect.right,
                y: rect.bottom,
            };
            unsafe { SetLastError(WIN32_ERROR(0)) };
            let top_left_ok = unsafe { ClientToScreen(hwnd, &mut top_left) }.as_bool();
            let bottom_right_ok = unsafe { ClientToScreen(hwnd, &mut bottom_right) }.as_bool();
            if !top_left_ok || !bottom_right_ok {
                let error = unsafe { GetLastError() }.0;
                failed_fields.push(format!("client_to_screen:{error:#x}"));
                return None;
            }
            Some(RectEdges {
                left: top_left.x,
                top: top_left.y,
                right: bottom_right.x,
                bottom: bottom_right.y,
            })
        });
        let insets = outer_rect
            .zip(client_screen_rect)
            .map(|(outer, client)| non_client_insets(outer, client));
        let dwm_extended_frame = read_dwm_rect(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS);
        let dwm_caption_buttons = read_dwm_rect(hwnd, DWMWA_CAPTION_BUTTON_BOUNDS);
        let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
        let style_raw = style.map(|value| format!("0x{value:08X}"));
        let ex_style_raw = ex_style.map(|value| format!("0x{value:08X}"));
        let dwm_extended_frame_error = dwm_extended_frame.as_ref().err().cloned();
        let dwm_extended_frame = dwm_extended_frame.ok();
        let dwm_caption_buttons_error = dwm_caption_buttons.as_ref().err().cloned();
        let dwm_caption_buttons = dwm_caption_buttons.ok();

        crate::log_info!(
            "windowstyle",
            "snapshot",
            "native window style snapshot",
            label = label,
            step = step,
            hwnd = format!("0x{:X}", hwnd.0 as usize),
            title = title,
            class = class_name,
            x = outer_rect.map(|value| value.left),
            y = outer_rect.map(|value| value.top),
            width = outer_rect.map(RectEdges::width),
            height = outer_rect.map(RectEdges::height),
            client_width = client_rect.map(RectEdges::width),
            client_height = client_rect.map(RectEdges::height),
            visible = visible,
            client_screen_x = client_screen_rect.map(|value| value.left),
            client_screen_y = client_screen_rect.map(|value| value.top),
            client_screen_right = client_screen_rect.map(|value| value.right),
            client_screen_bottom = client_screen_rect.map(|value| value.bottom)
        );

        crate::log_info!(
            "windowstyle",
            "snapshot_style",
            "native window style snapshot",
            label = label,
            step = step,
            non_client_left = insets.as_ref().map(|value| value.left),
            non_client_top = insets.as_ref().map(|value| value.top),
            non_client_right = insets.as_ref().map(|value| value.right),
            non_client_bottom = insets.as_ref().map(|value| value.bottom),
            style = style_raw,
            style_flags = decoded.as_ref().map(|value| value.style_flags.join("|")),
            ex_style = ex_style_raw,
            ex_style_flags = decoded.as_ref().map(|value| value.ex_style_flags.join("|")),
            tauri_decorated = decorated,
            dwm_extended_frame = dwm_extended_frame,
            dwm_extended_frame_error = dwm_extended_frame_error,
            dwm_caption_buttons = dwm_caption_buttons,
            dwm_caption_buttons_error = dwm_caption_buttons_error
        );

        if !failed_fields.is_empty() {
            log_failure_once(label, "native_query_failed", step, &failed_fields.join("|"));
        }
        if !title_available || !decorated_available {
            log_failure_once(
                label,
                "tauri_query_failed",
                step,
                "TAURI_WINDOW_QUERY_FAILED",
            );
        }
    }

    fn read_style(
        hwnd: windows::Win32::Foundation::HWND,
        index: windows::Win32::UI::WindowsAndMessaging::WINDOW_LONG_PTR_INDEX,
        field: &'static str,
        failed_fields: &mut Vec<String>,
    ) -> Option<u32> {
        unsafe { SetLastError(WIN32_ERROR(0)) };
        let value = unsafe { GetWindowLongPtrW(hwnd, index) };
        let error = unsafe { GetLastError() }.0;
        if error == 0 {
            Some(value as u32)
        } else {
            failed_fields.push(format!("{field}:{error:#x}"));
            None
        }
    }

    fn rect_edges(rect: RECT) -> RectEdges {
        RectEdges {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }

    fn read_dwm_rect(
        hwnd: windows::Win32::Foundation::HWND,
        attribute: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE,
    ) -> Result<String, String> {
        let mut rect = RECT::default();
        unsafe {
            DwmGetWindowAttribute(
                hwnd,
                attribute,
                (&mut rect as *mut RECT).cast(),
                std::mem::size_of::<RECT>() as u32,
            )
        }
        .map(|()| format!("{},{},{},{}", rect.left, rect.top, rect.right, rect.bottom))
        .map_err(|error| format!("{:#x}", error.code().0 as u32))
    }

    fn log_failure_once(label: &str, event: &str, step: &'static str, reason: &str) {
        let key = format!("{label}|{event}|{reason}");
        let failures = REPORTED_FAILURES.get_or_init(|| Mutex::new(HashSet::new()));
        let is_new = match failures.try_lock() {
            Ok(mut reported) => reported.insert(key),
            Err(TryLockError::Poisoned(error)) => error.into_inner().insert(key),
            Err(TryLockError::WouldBlock) => true,
        };
        if is_new {
            crate::log_info!(
                "windowstyle",
                event,
                "native window style probe could not read every field",
                label = label,
                step = step,
                reason = reason
            );
        }
    }

    pub(super) fn start_startup_sweep(app: AppHandle<Wry>) {
        if let Err(error) = thread::Builder::new()
            .name("window-style-probe".into())
            .spawn(move || {
                let mut previous_monitors = None;
                let sweep = catch_unwind(AssertUnwindSafe(|| {
                    for (delay, step) in [
                        (Duration::ZERO, "startup_sweep_0s"),
                        (Duration::from_secs(3), "startup_sweep_3s"),
                        (Duration::from_secs(12), "startup_sweep_15s"),
                    ] {
                        if !delay.is_zero() {
                            thread::sleep(delay);
                        }
                        log_monitor_snapshots(&app, step, &mut previous_monitors);
                        let mut windows = app.webview_windows().into_values().collect::<Vec<_>>();
                        windows.sort_by_key(|window| window.label().to_owned());
                        for window in &windows {
                            log_window(window, step);
                        }
                        if windows.is_empty() {
                            crate::log_info!(
                                "windowstyle",
                                "sweep_empty",
                                "no webview windows available during style sweep",
                                step = step
                            );
                        }
                    }
                }));
                if sweep.is_err() {
                    log_failure_once(
                        "<startup_sweep>",
                        "sweep_panicked",
                        "startup_sweep",
                        "SWEEP_PANICKED",
                    );
                }
            })
        {
            crate::log_info!(
                "windowstyle",
                "sweep_unavailable",
                "native window style startup sweep could not start",
                reason = "THREAD_SPAWN_FAILED"
            );
            let _ = error;
        }
    }
}

#[cfg(not(windows))]
mod native {
    use tauri::{AppHandle, WebviewWindow, Wry};

    pub(super) fn log_window(_window: &WebviewWindow<Wry>, _step: &'static str) {}

    pub(super) fn start_startup_sweep(_app: AppHandle<Wry>) {}
}

pub(super) fn log_window(window: &tauri::WebviewWindow<tauri::Wry>, step: &'static str) {
    native::log_window(window, step);
}

pub(super) fn start_startup_sweep(app: tauri::AppHandle<tauri::Wry>) {
    native::start_startup_sweep(app);
}

#[cfg(test)]
mod tests {
    use super::{
        decode_style, non_client_insets, DecodedStyle, NonClientInsets, RectEdges, GEOMETRY_FIELDS,
        MONITOR_SNAPSHOT_FAILED_FIELDS, MONITOR_SNAPSHOT_FIELDS, STYLE_FIELDS,
    };
    use std::collections::HashSet;

    #[test]
    fn client_rect_matching_outer_rect_has_zero_non_client_insets() {
        let rect = RectEdges {
            left: 100,
            top: 200,
            right: 500,
            bottom: 400,
        };

        assert_eq!(
            non_client_insets(rect, rect),
            NonClientInsets {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            }
        );
    }

    #[test]
    fn client_rect_inside_outer_rect_reports_each_non_client_inset() {
        assert_eq!(
            non_client_insets(
                RectEdges {
                    left: 100,
                    top: 200,
                    right: 500,
                    bottom: 400,
                },
                RectEdges {
                    left: 105,
                    top: 230,
                    right: 495,
                    bottom: 395,
                },
            ),
            NonClientInsets {
                left: 5,
                top: 30,
                right: 5,
                bottom: 5,
            }
        );
    }

    #[test]
    fn observed_decorated_window_style_decodes_title_bar_flags() {
        assert_eq!(
            decode_style(0x14CB_0000, 0),
            DecodedStyle {
                style_flags: vec![
                    "WS_CAPTION",
                    "WS_SYSMENU",
                    "WS_MINIMIZEBOX",
                    "WS_MAXIMIZEBOX",
                    "WS_VISIBLE",
                    "WS_CLIPSIBLINGS",
                ],
                ex_style_flags: vec![],
            }
        );
    }

    #[test]
    fn popup_window_style_decodes_without_title_bar_flags() {
        assert_eq!(
            decode_style(0x9400_0000, 0),
            DecodedStyle {
                style_flags: vec!["WS_POPUP", "WS_VISIBLE", "WS_CLIPSIBLINGS"],
                ex_style_flags: vec![],
            }
        );
    }

    #[test]
    fn requested_extended_style_flags_have_stable_names_and_order() {
        let ex_style = 0x0000_0080
            | 0x0000_0008
            | 0x0008_0000
            | 0x0000_0020
            | 0x0800_0000
            | 0x0004_0000
            | 0x0000_0100;
        assert_eq!(
            decode_style(0, ex_style).ex_style_flags,
            vec![
                "WS_EX_TOOLWINDOW",
                "WS_EX_TOPMOST",
                "WS_EX_LAYERED",
                "WS_EX_TRANSPARENT",
                "WS_EX_NOACTIVATE",
                "WS_EX_APPWINDOW",
                "WS_EX_WINDOWEDGE",
            ]
        );
    }

    #[test]
    fn snapshot_events_stay_within_the_logging_budget_and_cover_the_original_fields() {
        // MAX_FIELDS in logging.rs is 16; keep this literal aligned with that limit.
        assert!(GEOMETRY_FIELDS.len() <= 16);
        assert!(STYLE_FIELDS.len() <= 16);
        assert_eq!(GEOMETRY_FIELDS[0], "label");
        assert_eq!(GEOMETRY_FIELDS[1], "step");
        assert_eq!(STYLE_FIELDS[0], "label");
        assert_eq!(STYLE_FIELDS[1], "step");

        let geometry_unique = GEOMETRY_FIELDS.iter().copied().collect::<HashSet<_>>();
        let style_unique = STYLE_FIELDS.iter().copied().collect::<HashSet<_>>();
        assert_eq!(geometry_unique.len(), GEOMETRY_FIELDS.len());
        assert_eq!(style_unique.len(), STYLE_FIELDS.len());

        let overlap = GEOMETRY_FIELDS
            .iter()
            .copied()
            .filter(|field| STYLE_FIELDS.contains(field))
            .collect::<HashSet<_>>();
        assert_eq!(overlap, HashSet::from(["label", "step"]));

        let actual = GEOMETRY_FIELDS
            .into_iter()
            .chain(STYLE_FIELDS)
            .collect::<HashSet<_>>();
        let original = [
            "label",
            "step",
            "hwnd",
            "title",
            "class",
            "x",
            "y",
            "width",
            "height",
            "client_width",
            "client_height",
            "client_screen_x",
            "client_screen_y",
            "client_screen_right",
            "client_screen_bottom",
            "non_client_left",
            "non_client_top",
            "non_client_right",
            "non_client_bottom",
            "visible",
            "style",
            "style_flags",
            "ex_style",
            "ex_style_flags",
            "tauri_decorated",
            "dwm_extended_frame",
            "dwm_extended_frame_error",
            "dwm_caption_buttons",
            "dwm_caption_buttons_error",
        ]
        .into_iter()
        .collect::<HashSet<_>>();

        assert_eq!(actual.len(), 29);
        assert_eq!(actual, original);
    }

    #[test]
    fn snapshot_log_calls_use_the_tested_field_names_in_order() {
        fn logged_fields<'a>(source: &'a str, event: &str) -> Vec<&'a str> {
            let marker = format!(
                "crate::log_info!(\n            \"windowstyle\",\n            \"{event}\","
            );
            let start = source.find(&marker).expect("snapshot log call");
            let rest = &source[start + marker.len()..];
            let end = rest.find("\n        );").expect("log call terminator");

            rest[..end]
                .lines()
                .filter_map(|line| line.trim().split_once(" = ").map(|(field, _)| field))
                .collect()
        }

        let source = include_str!("window_style_probe.rs");
        let geometry_call_fields = logged_fields(source, "snapshot");
        let style_call_fields = logged_fields(source, "snapshot_style");
        assert_eq!(geometry_call_fields.as_slice(), GEOMETRY_FIELDS.as_slice());
        assert_eq!(style_call_fields.as_slice(), STYLE_FIELDS.as_slice());
    }

    #[test]
    fn monitor_snapshot_fields_fit_the_logging_budget_and_have_no_redacted_names() {
        assert!(MONITOR_SNAPSHOT_FIELDS.len() <= 16);
        assert!(MONITOR_SNAPSHOT_FIELDS.contains(&"step"));
        for field in MONITOR_SNAPSHOT_FIELDS {
            let lower = field.to_ascii_lowercase();
            assert!(
                ["token", "auth", "key", "secret", "password", "steamid", "account", "name"]
                    .iter()
                    .all(|needle| !lower.contains(needle)),
                "{field}"
            );
        }
    }

    #[test]
    fn monitor_snapshot_log_call_uses_the_tested_field_names_in_order() {
        let source = include_str!("window_style_probe.rs");
        let event = source
            .find("\"monitor_snapshot\",")
            .expect("monitor snapshot log call");
        let start = source[..event]
            .rfind("crate::log_info!(")
            .expect("log macro");
        let rest = &source[event + "\"monitor_snapshot\",".len()..];
        let end = rest.find("\n            );").expect("log call terminator");
        let actual = rest[..end]
            .lines()
            .filter_map(|line| line.trim().split_once(" = ").map(|(field, _)| field))
            .collect::<Vec<_>>();
        assert!(start < event, "event belongs to a log call");
        assert_eq!(actual.as_slice(), MONITOR_SNAPSHOT_FIELDS.as_slice());
    }

    #[test]
    fn monitor_snapshot_failed_fields_fit_the_logging_budget_and_have_no_redacted_names() {
        assert!(MONITOR_SNAPSHOT_FAILED_FIELDS.len() <= 16);
        assert!(MONITOR_SNAPSHOT_FAILED_FIELDS.contains(&"step"));
        for field in MONITOR_SNAPSHOT_FAILED_FIELDS {
            let lower = field.to_ascii_lowercase();
            assert!(
                ["token", "auth", "key", "secret", "password", "steamid", "account", "name"]
                    .iter()
                    .all(|needle| !lower.contains(needle)),
                "{field}"
            );
        }
    }

    #[test]
    fn monitor_snapshot_failed_log_call_uses_the_tested_field_names_in_order() {
        let source = include_str!("window_style_probe.rs");
        let event = source
            .find("\"monitor_snapshot_failed\",")
            .expect("monitor snapshot failed log call");
        let start = source[..event]
            .rfind("crate::log_info!(")
            .expect("log macro");
        let rest = &source[event + "\"monitor_snapshot_failed\",".len()..];
        let end = rest
            .find("\n                );")
            .expect("log call terminator");
        let actual = rest[..end]
            .lines()
            .filter_map(|line| line.trim().split_once(" = ").map(|(field, _)| field))
            .collect::<Vec<_>>();
        assert!(start < event, "event belongs to a log call");
        assert_eq!(actual.as_slice(), MONITOR_SNAPSHOT_FAILED_FIELDS.as_slice());
    }
}

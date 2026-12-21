//! Overlay capture policy. Owner decision 2026-12-09 (DEC-OVERLAY-CAPTURE-VISIBLE-20261209): Kohbor's
//! overlay windows are visible in screenshots, OBS and other desktop capture, so a player who shares a
//! capture shows Kohbor. Kohbor's own readers stay clean because overlay windows keep out of the regions
//! they read (`overlay::PROTECTED_REGIONS`; the timers strip sits below the top-bar portrait band).
//! A player who wants overlays hidden from capture can start the app with `KOHBOR_HIDE_OVERLAYS_FROM_CAPTURE=1`
//! until a settings switch exists.

pub(crate) fn hide_from_capture_requested() -> bool {
    std::env::var("KOHBOR_HIDE_OVERLAYS_FROM_CAPTURE").is_ok_and(|value| value == "1")
}

pub(crate) fn apply(window: &tauri::WebviewWindow<tauri::Wry>) -> Result<(), String> {
    if !should_exclude(window.label()) {
        return Err(format!("window '{}' is not an overlay", window.label()));
    }

    #[cfg(windows)]
    window
        .set_content_protected(hide_from_capture_requested())
        .map_err(|error| format!("could not set overlay capture visibility: {error}"))?;

    Ok(())
}

fn should_exclude(label: &str) -> bool {
    matches!(label, "overlay" | "hud" | "orb" | "draft" | "timers")
}

#[cfg(test)]
mod tests {
    use super::should_exclude;

    #[test]
    fn handles_every_overlay_window_but_not_the_control_window() {
        for label in ["overlay", "hud", "orb", "draft", "timers"] {
            assert!(should_exclude(label), "{label} is an overlay window");
        }
        assert!(!should_exclude("control"));
    }
}
